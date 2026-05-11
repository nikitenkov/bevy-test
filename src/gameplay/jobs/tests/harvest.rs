use super::*;

fn harvest_job_snapshots(app: &mut App, settlement: Entity) -> Vec<TestingJobSnapshot> {
    collect_settlement_job_snapshots(app.world_mut(), settlement)
        .into_iter()
        .filter(|job| job.kind == JobKind::Harvest)
        .collect()
}

fn is_public_stock_harvest_sink(sink: Option<&JobHarvestDeliverySink>) -> bool {
    sink.is_none_or(|sink| sink.0 == ResourceSink::PublicStock)
}

#[test]
fn harvest_jobs_wait_for_fixed_owned_refresh_after_target_changes() {
    let mut app = bootstrapped_gameplay_app();
    seed_bootstrapped_job_planning_runtime(app.world_mut());

    let (settlement, baseline_stick_amount) = {
        let world = app.world_mut();
        let settlement = world
            .query_filtered::<Entity, With<PlayerControlledSettlement>>()
            .single(world)
            .unwrap();
        let baseline_stick_amount = world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &JobResourceAmount,
                Option<&JobHarvestDeliverySink>,
            )>()
            .iter(world)
            .filter(|(kind, lifecycle, amount, sink)| {
                **kind == JobKind::Harvest
                    && **lifecycle == JobLifecycle::Open
                    && amount.resource == test_id("sticks")
                    && is_public_stock_harvest_sink(*sink)
            })
            .map(|(_, _, amount, _)| amount.amount)
            .sum::<u32>();
        (settlement, baseline_stick_amount)
    };

    {
        let world = app.world_mut();
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("player settlement should expose resource targets");
        targets.set_reserve_days(0);
        targets.set(test_id("sticks"), 20);
    }

    run_update_step(&mut app);

    let unchanged_amount = {
        let world = app.world_mut();
        world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &JobResourceAmount,
                Option<&JobHarvestDeliverySink>,
            )>()
            .iter(world)
            .filter(|(kind, lifecycle, amount, sink)| {
                **kind == JobKind::Harvest
                    && **lifecycle == JobLifecycle::Open
                    && amount.resource == test_id("sticks")
                    && is_public_stock_harvest_sink(*sink)
            })
            .map(|(_, _, amount, _)| amount.amount)
            .sum::<u32>()
    };
    assert_eq!(unchanged_amount, baseline_stick_amount);

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let refreshed_amount = {
        let world = app.world_mut();
        world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &JobResourceAmount,
                Option<&JobHarvestDeliverySink>,
            )>()
            .iter(world)
            .filter(|(kind, lifecycle, amount, sink)| {
                **kind == JobKind::Harvest
                    && matches!(**lifecycle, JobLifecycle::Open | JobLifecycle::Claimed)
                    && amount.resource == test_id("sticks")
                    && is_public_stock_harvest_sink(*sink)
            })
            .map(|(_, _, amount, _)| amount.amount)
            .sum::<u32>()
    };
    assert_eq!(refreshed_amount, 8);
}

#[test]
fn harvest_jobs_wait_for_fixed_owned_refresh_after_world_node_changes() {
    let mut app = jobs_test_app();
    let settlement = {
        let world = app.world_mut();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 4), 1).build(),
        ));
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(94), "World Dirty");
        let settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        let _ = fixture.public_storage(GridPosition::new(2, 1), 16);
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("sticks"), 2);
        targets.set_reserve_days(0);
        settlement
    };

    run_jobs_update(&mut app);

    let initial_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &BelongsToSettlement)>()
            .iter(world)
            .filter(|(kind, lifecycle, belongs_to)| {
                **kind == JobKind::Harvest
                    && **lifecycle == JobLifecycle::Open
                    && belongs_to.settlement() == settlement
            })
            .count()
    };
    assert_eq!(initial_jobs, 0);

    {
        let world = app.world_mut();
        let node = world
            .spawn((
                Name::new("Fresh Sticks"),
                crate::gameplay::world::ResourceNodeRootBundle::new(
                    GridPosition::new(4, 1),
                    node_kinds::STICK_SCRUB,
                ),
            ))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            world,
            node,
            crate::gameplay::world::HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("sticks"), 2),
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
        );
    }

    run_update_step(&mut app);

    let update_only_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &BelongsToSettlement)>()
            .iter(world)
            .filter(|(kind, lifecycle, belongs_to)| {
                **kind == JobKind::Harvest
                    && **lifecycle == JobLifecycle::Open
                    && belongs_to.settlement() == settlement
            })
            .count()
    };
    assert_eq!(update_only_jobs, 0);

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let refreshed_jobs = {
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
                **kind == JobKind::Harvest
                    && matches!(**lifecycle, JobLifecycle::Open | JobLifecycle::Claimed)
                    && belongs_to.settlement() == settlement
                    && amount.resource == test_id("sticks")
                    && amount.amount == 2
            })
            .count()
    };
    assert_eq!(refreshed_jobs, 1);
}

#[test]
fn undiscovered_harvest_sources_do_not_produce_jobs() {
    let mut app = jobs_test_app();
    let settlement = {
        let world = app.world_mut();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 4), 1).build(),
        ));
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(95), "Hidden Harvest");
        let settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        let _ = fixture.public_storage(GridPosition::new(2, 1), 16);
        let _ = fixture.resource_node_with_facets(
            GridPosition::new(4, 1),
            node_kinds::STICK_SCRUB,
            &[crate::gameplay::world::HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("sticks"), 2),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: None,
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            }],
        );
        crate::gameplay::world::testing::exploration::discover_cells_for_tests(
            world,
            [GridPosition::new(0, 1)],
        );
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("sticks"), 2);
        targets.set_reserve_days(0);
        settlement
    };

    run_jobs_update(&mut app);

    assert!(
        harvest_job_snapshots(&mut app, settlement)
            .into_iter()
            .all(|job| {
                job.resource_amount
                    .is_none_or(|amount| amount.resource != test_id("sticks"))
            }),
        "undiscovered harvest roots should not produce stick jobs"
    );
}

#[test]
fn debug_full_vision_does_not_make_undiscovered_harvest_sources_produce_jobs() {
    let mut app = jobs_test_app();
    let settlement = {
        let world = app.world_mut();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 4), 1).build(),
        ));
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(9_501), "Debug Hidden Harvest");
        let settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        let _ = fixture.public_storage(GridPosition::new(2, 1), 16);
        let _ = fixture.resource_node_with_facets(
            GridPosition::new(4, 1),
            node_kinds::STICK_SCRUB,
            &[crate::gameplay::world::HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("sticks"), 2),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: None,
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            }],
        );
        crate::gameplay::world::testing::exploration::discover_cells_for_tests(
            world,
            [GridPosition::new(0, 1)],
        );
        world.insert_resource(crate::gameplay::world::ExplorationPresentationMode::DebugFullVision);
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("sticks"), 2);
        targets.set_reserve_days(0);
        settlement
    };

    run_jobs_update(&mut app);

    assert!(
        harvest_job_snapshots(&mut app, settlement)
            .into_iter()
            .all(|job| {
                job.resource_amount
                    .is_none_or(|amount| amount.resource != test_id("sticks"))
            }),
        "debug full vision must not make undiscovered harvest roots produce stick jobs"
    );
}

#[test]
fn discovered_harvest_sources_produce_jobs() {
    let mut app = jobs_test_app();
    let settlement = {
        let world = app.world_mut();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 4), 1).build(),
        ));
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(96), "Known Harvest");
        let settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        let _ = fixture.public_storage(GridPosition::new(2, 1), 16);
        let _ = fixture.resource_node_with_facets(
            GridPosition::new(4, 1),
            node_kinds::STICK_SCRUB,
            &[crate::gameplay::world::HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("sticks"), 2),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: None,
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            }],
        );
        crate::gameplay::world::testing::exploration::discover_cells_for_tests(
            world,
            [GridPosition::new(4, 1)],
        );
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("sticks"), 2);
        targets.set_reserve_days(0);
        settlement
    };

    run_jobs_update(&mut app);

    let jobs = harvest_job_snapshots(&mut app, settlement);
    assert!(
        jobs.into_iter().any(|job| {
            matches!(job.lifecycle, JobLifecycle::Open | JobLifecycle::Claimed)
                && job.resource_amount.is_some_and(|amount| {
                    amount.resource == test_id("sticks") && amount.amount == 2
                })
        }),
        "discovered harvest roots should produce stick jobs"
    );
}

#[test]
fn discovering_hidden_harvest_sources_creates_jobs_without_mutating_the_node_entity() {
    let mut app = jobs_test_app();
    let (settlement, node) = {
        let world = app.world_mut();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 4), 1).build(),
        ));
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(97), "Discovery Dirtying");
        let settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        let _ = fixture.public_storage(GridPosition::new(2, 1), 16);
        let node = fixture.resource_node_with_facets(
            GridPosition::new(4, 1),
            node_kinds::STICK_SCRUB,
            &[crate::gameplay::world::HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("sticks"), 2),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: None,
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            }],
        );
        crate::gameplay::world::testing::exploration::discover_cells_for_tests(
            world,
            [GridPosition::new(0, 1)],
        );
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("sticks"), 2);
        targets.set_reserve_days(0);
        (settlement, node)
    };

    run_jobs_update(&mut app);
    assert!(
        harvest_job_snapshots(&mut app, settlement).is_empty(),
        "hidden harvest roots should not produce jobs before discovery"
    );

    crate::gameplay::world::testing::exploration::discover_cells_for_tests(
        app.world_mut(),
        [GridPosition::new(4, 1)],
    );

    run_jobs_update(&mut app);

    let jobs = harvest_job_snapshots(&mut app, settlement);
    assert!(
        jobs.iter().any(|job| {
            matches!(job.lifecycle, JobLifecycle::Open | JobLifecycle::Claimed)
                && job.resource_amount.is_some_and(|amount| {
                    amount.resource == test_id("sticks") && amount.amount == 2
                })
        }),
        "discovering an existing hidden node should dirty harvest planning and create jobs"
    );
    assert!(
        app.world().get::<ResourceNode>(node).is_some(),
        "discovery should not require mutating or recreating the source node entity"
    );
}

#[test]
fn timber_tree_regrowth_refreshes_harvest_jobs_across_disappearance_and_reappearance() {
    let mut app = jobs_test_app();
    let (settlement, tree, initial_facet) = {
        let world = app.world_mut();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(10, 4), 1).build(),
        ));
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(127), "Timber Cycle");
        let settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        let storage = fixture.public_storage(GridPosition::new(2, 1), 16);
        let tree = fixture.authored_resource_node(GridPosition::new(4, 1), "timber_tree", 2);
        drop(fixture);
        world
            .get_mut::<Inventory>(storage)
            .expect("public storage should expose inventory")
            .add_stable(test_id("stone_axe"), 1);
        let initial_facet = world
            .get::<crate::gameplay::world::HarvestFacets>(tree)
            .and_then(|facets| facets.first())
            .expect("timber tree should expose a harvest facet");
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("wood_logs"), 2);
        targets.set_reserve_days(0);
        (settlement, tree, initial_facet)
    };

    run_jobs_update(&mut app);

    let initial_sources = {
        let world = app.world_mut();
        world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &BelongsToSettlement,
                &JobResourceAmount,
                &JobSource,
            )>()
            .iter(world)
            .filter_map(|(kind, lifecycle, belongs_to, amount, source)| {
                (*kind == JobKind::Harvest
                    && matches!(*lifecycle, JobLifecycle::Open | JobLifecycle::Claimed)
                    && belongs_to.settlement() == settlement
                    && amount.resource == test_id("wood_logs"))
                .then_some(match source.0 {
                    JobEndpoint::Entity(source) => source,
                    JobEndpoint::AnyPublicStorage => {
                        panic!("harvest jobs should keep an entity source")
                    }
                    JobEndpoint::None => panic!("harvest jobs should not clear their source"),
                })
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(initial_sources, vec![initial_facet]);

    app.world_mut()
        .entity_mut(initial_facet)
        .insert(ResourceNodeStock::new(test_id("wood_logs"), 0));
    run_update_step(&mut app);
    assert!(app.world().get_entity(tree).is_err());
    let due_time = app
        .world_mut()
        .query::<&crate::gameplay::world::PendingWholeNodeRespawn>()
        .single(app.world_mut())
        .expect("depleted timber trees should leave a pending regrowth record")
        .due_time();

    run_jobs_update(&mut app);

    let removed_sources = {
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
                **kind == JobKind::Harvest
                    && matches!(**lifecycle, JobLifecycle::Open | JobLifecycle::Claimed)
                    && belongs_to.settlement() == settlement
                    && amount.resource == test_id("wood_logs")
            })
            .count()
    };
    assert_eq!(removed_sources, 0);

    // Advance to stump→sapling due time; a sapling is spawned but no harvest facets yet.
    *app.world_mut()
        .resource_mut::<crate::gameplay::world::GameTime>() = due_time;
    run_update_step(&mut app);

    // The sapling→mature pending respawn is now scheduled; advance to its due time.
    let mature_due_time = app
        .world_mut()
        .query::<&crate::gameplay::world::PendingWholeNodeRespawn>()
        .single(app.world_mut())
        .expect("sapling→mature pending respawn should be present after stump→sapling fires")
        .due_time();
    *app.world_mut()
        .resource_mut::<crate::gameplay::world::GameTime>() = mature_due_time;
    run_update_step(&mut app);

    let respawned_facet = {
        let world = app.world_mut();
        let (_, _, facets) = world
            .query_filtered::<(
                &GridPosition,
                &crate::gameplay::economy::ResourceNodeKind,
                &crate::gameplay::world::HarvestFacets,
            ), With<ResourceNode>>()
            .iter(world)
            .find(|(position, kind, _)| {
                **position == GridPosition::new(4, 1) && **kind == node_kinds::TIMBER_TREE
            })
            .expect("timber tree should respawn at the original cell");
        facets
            .first()
            .expect("respawned timber tree should expose a harvest facet")
    };
    assert_ne!(respawned_facet, initial_facet);

    run_jobs_update(&mut app);

    let respawned_sources = {
        let world = app.world_mut();
        world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &BelongsToSettlement,
                &JobResourceAmount,
                &JobSource,
            )>()
            .iter(world)
            .filter_map(|(kind, lifecycle, belongs_to, amount, source)| {
                (*kind == JobKind::Harvest
                    && matches!(*lifecycle, JobLifecycle::Open | JobLifecycle::Claimed)
                    && belongs_to.settlement() == settlement
                    && amount.resource == test_id("wood_logs"))
                .then_some(match source.0 {
                    JobEndpoint::Entity(source) => source,
                    JobEndpoint::AnyPublicStorage => {
                        panic!("harvest jobs should keep an entity source")
                    }
                    JobEndpoint::None => panic!("harvest jobs should not clear their source"),
                })
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(respawned_sources, vec![respawned_facet]);
}

#[test]
fn timber_tree_harvest_jobs_require_a_publicly_fetchable_stone_axe() {
    let mut app = jobs_test_app();
    let (settlement, storage) = {
        let world = app.world_mut();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(10, 4), 1).build(),
        ));
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(128), "Woodcut Tool Gate");
        let settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        let storage = fixture.public_storage(GridPosition::new(2, 1), 16);
        let _ = fixture.authored_resource_node(GridPosition::new(4, 1), "timber_tree", 2);
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("wood_logs"), 2);
        targets.set_reserve_days(0);
        (settlement, storage)
    };

    run_jobs_update(&mut app);

    let blocked_job = harvest_job_snapshots(&mut app, settlement)
        .into_iter()
        .find(|job| {
            job.is_blocked()
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("wood_logs"),
                        amount: 2,
                    })
                && job.blocker()
                    == Some(JobBlocker::MissingTool {
                        tool: test_id("stone_axe"),
                    })
        })
        .expect("timber harvest should stay blocked until a stone axe is publicly fetchable");
    assert_eq!(
        blocked_job.blocker_wakeups,
        Some(JobBlockerWakeups::for_blocker(JobBlocker::MissingTool {
            tool: test_id("stone_axe"),
        }))
    );

    app.world_mut()
        .get_mut::<Inventory>(storage)
        .expect("public storage should expose inventory")
        .add_stable(test_id("sticks"), 1);

    run_jobs_update(&mut app);

    let still_blocked = harvest_job_snapshots(&mut app, settlement)
        .into_iter()
        .find(|job| job.entity == blocked_job.entity)
        .expect("missing-tool harvest job should stay present while unrelated stock changes");
    assert!(still_blocked.is_blocked());
    assert_eq!(still_blocked.blocker(), blocked_job.blocker());

    app.world_mut()
        .get_mut::<Inventory>(storage)
        .expect("public storage should expose inventory")
        .add_stable(test_id("stone_axe"), 1);

    run_jobs_update(&mut app);

    let reopened_job = harvest_job_snapshots(&mut app, settlement)
        .into_iter()
        .find(|job| {
            job.reopened_from(&blocked_job)
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("wood_logs"),
                        amount: 2,
                    })
        })
        .expect("timber harvest job should reopen once a stone axe becomes fetchable");
    assert!(matches!(
        reopened_job.lifecycle,
        JobLifecycle::Open | JobLifecycle::Claimed
    ));
    assert_eq!(reopened_job.blocker(), None);
}

#[test]
fn harvest_refresh_preserves_other_settlement_jobs_when_only_one_settlement_is_dirty() {
    let mut app = jobs_test_app();
    let (alpha, beta) = {
        let world = app.world_mut();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(12, 4), 1).build(),
        ));

        let mut alpha_fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(95), "Alpha Dirty");
        let alpha = alpha_fixture.settlement();
        let _ = alpha_fixture.citizen("Aster", GridPosition::new(0, 1));
        let _ = alpha_fixture.public_storage(GridPosition::new(1, 1), 16);

        let mut beta_fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(96), "Beta Stable");
        let beta = beta_fixture.settlement();
        let _ = beta_fixture.citizen("Bram", GridPosition::new(6, 1));
        let _ = beta_fixture.public_storage(GridPosition::new(7, 1), 16);

        world.entity_mut(alpha).insert(GridPosition::new(1, 1));
        world.entity_mut(beta).insert(GridPosition::new(7, 1));

        let alpha_node = world
            .spawn((
                Name::new("Alpha Sticks"),
                crate::gameplay::world::ResourceNodeRootBundle::new(
                    GridPosition::new(3, 1),
                    node_kinds::STICK_SCRUB,
                ),
            ))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            world,
            alpha_node,
            crate::gameplay::world::HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("sticks"), 2),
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
        );

        let beta_node = world
            .spawn((
                Name::new("Beta Sticks"),
                crate::gameplay::world::ResourceNodeRootBundle::new(
                    GridPosition::new(9, 1),
                    node_kinds::STICK_SCRUB,
                ),
            ))
            .id();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            world,
            beta_node,
            crate::gameplay::world::HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("sticks"), 3),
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
        );

        for settlement in [alpha, beta] {
            let mut targets = world
                .get_mut::<SettlementResourceTargets>(settlement)
                .expect("settlement should expose resource targets");
            targets.set(test_id("sticks"), if settlement == alpha { 2 } else { 3 });
            targets.set_reserve_days(0);
        }

        (alpha, beta)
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
            .filter(|(kind, lifecycle, belongs_to, _, amount)| {
                **kind == JobKind::Harvest
                    && **lifecycle == JobLifecycle::Open
                    && belongs_to.settlement() == beta
                    && amount.resource == test_id("sticks")
            })
            .map(|(_kind, _lifecycle, _belongs_to, source, amount)| (*source, *amount))
            .collect::<Vec<_>>();
        jobs.sort_by_key(|(source, amount)| {
            let entity = match source.0 {
                JobEndpoint::Entity(entity) => entity.to_bits(),
                JobEndpoint::None => u64::MAX - 1,
                JobEndpoint::AnyPublicStorage => u64::MAX,
            };
            (entity, amount.amount)
        });
        jobs
    };
    assert!(!baseline_beta_jobs.is_empty());

    {
        let world = app.world_mut();
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(alpha)
            .expect("alpha settlement should expose resource targets");
        targets.set(test_id("sticks"), 0);
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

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
            .filter(|(kind, lifecycle, belongs_to, _, amount)| {
                **kind == JobKind::Harvest
                    && **lifecycle == JobLifecycle::Open
                    && belongs_to.settlement() == beta
                    && amount.resource == test_id("sticks")
            })
            .map(|(_kind, _lifecycle, _belongs_to, source, amount)| (*source, *amount))
            .collect::<Vec<_>>();
        jobs.sort_by_key(|(source, amount)| {
            let entity = match source.0 {
                JobEndpoint::Entity(entity) => entity.to_bits(),
                JobEndpoint::None => u64::MAX - 1,
                JobEndpoint::AnyPublicStorage => u64::MAX,
            };
            (entity, amount.amount)
        });
        jobs
    };
    assert_eq!(beta_jobs_after_refresh, baseline_beta_jobs);
}

#[test]
fn harvest_jobs_spawn_once_for_bootstrap_resource_deficits() {
    let mut app = bootstrapped_gameplay_app();
    seed_bootstrapped_job_planning_runtime(app.world_mut());

    let expected_jobs = {
        let world = app.world_mut();
        let mut query = world.query::<(
            &JobKind,
            &JobLifecycle,
            &JobSource,
            &JobDestination,
            &JobResourceAmount,
            &JobPriorityInputs,
            Option<&JobHarvestDeliverySink>,
        )>();
        let jobs: Vec<_> = query
            .iter(world)
            .filter(|(kind, lifecycle, _, _, _, _, _)| {
                **kind == JobKind::Harvest && **lifecycle == JobLifecycle::Open
            })
            .map(
                |(kind, lifecycle, source, destination, resource_amount, priority_inputs, sink)| {
                    (
                        *kind,
                        *lifecycle,
                        *source,
                        *destination,
                        *resource_amount,
                        *priority_inputs,
                        sink.copied(),
                    )
                },
            )
            .collect();

        assert_eq!(jobs.len(), 5);
        let stick_jobs = jobs
            .iter()
            .filter(|(_, _, _, _, amount, _, _)| amount.resource == test_id("sticks"))
            .collect::<Vec<_>>();
        assert_eq!(stick_jobs.len(), 1);
        assert!(
            stick_jobs
                .iter()
                .all(|(_, _, _, _, amount, priority, sink)| {
                    amount.amount == 12
                        && priority.work_category == WorkCategory::Gathering
                        && matches!(
                            sink,
                            Some(JobHarvestDeliverySink(ResourceSink::Construction { .. }))
                        )
                })
        );
        let stone_jobs = jobs
            .iter()
            .filter(|(_, _, _, _, amount, _, _)| amount.resource == test_id("stone"))
            .collect::<Vec<_>>();
        assert_eq!(stone_jobs.len(), 2);
        assert!(stone_jobs.iter().all(|(_, _, _, _, _, priority, _)| {
            priority.work_category == WorkCategory::Gathering
        }));
        let food_jobs = jobs
            .iter()
            .filter(
                |(_kind, _lifecycle, _source, _destination, amount, _priority, _sink)| {
                    amount.resource != test_id("sticks") && amount.resource != test_id("stone")
                },
            )
            .collect::<Vec<_>>();
        assert_eq!(food_jobs.len(), 2);
        assert_eq!(
            food_jobs
                .iter()
                .map(
                    |(_kind, _lifecycle, _source, _destination, amount, _priority, _sink)| {
                        amount.amount
                    },
                )
                .sum::<u32>(),
            8
        );

        jobs.iter()
            .map(
                |(_kind, _lifecycle, source, destination, amount, _priority, sink)| {
                    (*source, *destination, *amount, *sink)
                },
            )
            .collect::<Vec<_>>()
    };

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let mut query = world.query::<(
        &JobKind,
        &JobLifecycle,
        &JobSource,
        &JobDestination,
        &JobResourceAmount,
        Option<&JobHarvestDeliverySink>,
    )>();
    let jobs: Vec<_> = query
        .iter(world)
        .filter(|(kind, lifecycle, _, _, _, _)| {
            **kind == JobKind::Harvest && **lifecycle == JobLifecycle::Open
        })
        .map(|(_kind, _lifecycle, source, destination, amount, sink)| {
            (*source, *destination, *amount, sink.copied())
        })
        .collect();

    assert_eq!(jobs.len(), 5);
    assert_eq!(jobs, expected_jobs);
}

#[test]
fn bootstrapped_harvest_jobs_target_harvest_facets() {
    let mut app = bootstrapped_gameplay_app();
    seed_bootstrapped_job_planning_runtime(app.world_mut());
    let world = app.world_mut();
    let mut query = world.query::<(&JobKind, &JobLifecycle, &JobSource)>();
    let harvest_sources = query
        .iter(world)
        .filter(|(kind, lifecycle, _source)| {
            **kind == JobKind::Harvest && **lifecycle == JobLifecycle::Open
        })
        .map(|(_kind, _lifecycle, source)| *source)
        .collect::<Vec<_>>();

    assert!(!harvest_sources.is_empty());
    for source in harvest_sources {
        let JobEndpoint::Entity(source) = source.0 else {
            panic!("harvest jobs should always point at a concrete source entity");
        };
        let owner = world
            .get::<crate::gameplay::world::HarvestFacetOf>(source)
            .expect("bootstrapped harvest jobs should target harvest facets");
        assert!(world.get::<ResourceNode>(owner.owner()).is_some());
    }
}

#[test]
fn harvest_jobs_split_same_resource_across_multiple_facets_on_one_root() {
    let mut app = jobs_test_app();
    let settlement;
    {
        let world = app.world_mut();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 4), 1).build(),
        ));
        let root = {
            let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(77), "Split");
            settlement = fixture.settlement();
            let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
            let _ = fixture.public_storage(GridPosition::new(1, 0), 4);
            fixture.resource_node(
                GridPosition::new(3, 0),
                node_kinds::STICK_SCRUB,
                crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
                ResourceNodeStock::new(test_id("sticks"), 1),
            )
        };
        world.spawn(crate::gameplay::world::runtime::HarvestFacetBundle::new(
            root,
            crate::gameplay::world::HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("sticks"), 1),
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
        ));
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement fixtures should provide resource targets");
        targets.set(test_id("sticks"), 2);
        targets.set_reserve_days(0);
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let mut query = world.query::<(
        &JobKind,
        &JobLifecycle,
        &JobSource,
        &JobResourceAmount,
        &BelongsToSettlement,
    )>();
    let stick_jobs = query
        .iter(world)
        .filter(|(kind, lifecycle, _source, amount, belongs_to)| {
            **kind == JobKind::Harvest
                && **lifecycle == JobLifecycle::Open
                && amount.resource == test_id("sticks")
                && belongs_to.settlement() == settlement
        })
        .map(|(_kind, _lifecycle, source, amount, _belongs_to)| (*source, *amount))
        .collect::<Vec<_>>();

    assert_eq!(stick_jobs.len(), 2);
    assert!(stick_jobs.iter().all(|(source, amount)| {
        matches!(source.0, JobEndpoint::Entity(entity) if world.get::<crate::gameplay::world::HarvestFacetOf>(entity).is_some())
            && amount.amount == 1
    }));
    assert_ne!(stick_jobs[0].0, stick_jobs[1].0);
}

#[test]
fn harvest_jobs_cancel_when_the_target_deficit_goes_away() {
    let mut app = bootstrapped_gameplay_app();
    seed_bootstrapped_job_planning_runtime(app.world_mut());

    {
        let world = app.world_mut();
        let settlement = world
            .query_filtered::<Entity, With<PlayerControlledSettlement>>()
            .single(world)
            .unwrap();
        let mut settlement_entity = world.entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(test_id("sticks"), 0);
        targets.set(test_id("stone"), 0);
        targets.set_reserve_days(0);
    }
    {
        let world = app.world_mut();
        let site = world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(world)
            .unwrap();
        let mut site_entity = world.entity_mut(site);
        let mut inventory = site_entity.get_mut::<Inventory>().unwrap();
        inventory.add_stable(test_id("sticks"), 12);
        inventory.add_stable(test_id("stone"), 8);
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let mut query = world.query::<(&JobKind, &JobLifecycle)>();
    let cancelled_harvest_jobs = query
        .iter(world)
        .filter(|(kind, lifecycle)| {
            **kind == JobKind::Harvest && **lifecycle == JobLifecycle::Cancelled
        })
        .count();

    assert_eq!(cancelled_harvest_jobs, 4);
}

#[test]
fn harvest_jobs_reopen_and_update_existing_entities_via_shared_non_transfer_sync() {
    let mut app = bootstrapped_gameplay_app();
    seed_bootstrapped_job_planning_runtime(app.world_mut());

    let harvest_job = {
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
            .find_map(|(entity, kind, lifecycle, source, amount)| {
                (*kind == JobKind::Harvest
                    && *lifecycle == JobLifecycle::Open
                    && amount.resource == test_id("sticks"))
                .then_some((entity, *source, *amount))
            })
            .expect("bootstrapped app should create an open stick harvest job")
    };

    {
        let world = app.world_mut();
        let (entity, source, original_amount) = harvest_job;
        let settlement = world
            .get::<BelongsToSettlement>(entity)
            .expect("harvest job should belong to a settlement")
            .settlement();
        {
            let mut job = world.entity_mut(entity);
            let next = job
                .get::<JobLifecycle>()
                .expect("harvest job should have lifecycle")
                .transition(JobLifecycle::Claimed)
                .unwrap()
                .transition(JobLifecycle::Completed)
                .unwrap();
            *job.get_mut::<JobLifecycle>().unwrap() = next;
            *job.get_mut::<JobDestination>()
                .expect("harvest job should have destination") = JobDestination(JobEndpoint::None);
            *job.get_mut::<JobResourceAmount>()
                .expect("harvest job should have resource amount") = JobResourceAmount {
                resource: original_amount.resource,
                amount: 1,
            };
        }
        let mut settlement_targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should have resource targets");
        settlement_targets.set(test_id("sticks"), 20);

        assert!(matches!(source.0, JobEndpoint::Entity(_)));
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let (entity, source, original_amount) = harvest_job;
    let job = world.entity(entity);

    assert_eq!(job.get::<JobLifecycle>(), Some(&JobLifecycle::Open));
    assert_eq!(
        job.get::<JobDestination>(),
        Some(&JobDestination(JobEndpoint::AnyPublicStorage))
    );
    assert_eq!(job.get::<JobSource>(), Some(&source));
    assert_eq!(job.get::<JobResourceAmount>(), Some(&original_amount));
}

#[test]
fn harvest_jobs_converge_across_target_oscillation_without_duplicates() {
    let mut app = bootstrapped_gameplay_app();
    seed_bootstrapped_job_planning_runtime(app.world_mut());

    {
        let world = app.world_mut();
        let settlement = world
            .query_filtered::<Entity, With<PlayerControlledSettlement>>()
            .single(world)
            .unwrap();
        let site = world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(world)
            .unwrap();
        {
            let mut targets = world
                .get_mut::<SettlementResourceTargets>(settlement)
                .expect("settlement should expose resource targets");
            targets.set(test_id("sticks"), 0);
            targets.set(test_id("stone"), 0);
            targets.set_reserve_days(0);
        }
        {
            let mut inventory = world
                .get_mut::<Inventory>(site)
                .expect("construction site should expose inventory");
            inventory.add_stable(test_id("sticks"), 12);
            inventory.add_stable(test_id("stone"), 8);
        }
    }

    run_jobs_update(&mut app);

    let open_stick_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &JobResourceAmount)>()
            .iter(world)
            .filter(|(kind, lifecycle, amount)| {
                **kind == JobKind::Harvest
                    && **lifecycle == JobLifecycle::Open
                    && amount.resource == test_id("sticks")
            })
            .count()
    };
    assert_eq!(open_stick_jobs, 0);

    {
        let world = app.world_mut();
        let settlement = world
            .query_filtered::<Entity, With<PlayerControlledSettlement>>()
            .single(world)
            .unwrap();
        let current_owned = world
            .get::<SettlementStorageSummary>(settlement)
            .and_then(|summary| {
                summary
                    .get(test_id("sticks"))
                    .map(|summary| summary.total_owned)
            })
            .unwrap_or(0);
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("sticks"), current_owned + 8);
    }

    run_jobs_update(&mut app);

    let open_stick_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &JobDestination, &JobResourceAmount)>()
            .iter(world)
            .filter(|(kind, lifecycle, destination, amount)| {
                **kind == JobKind::Harvest
                    && **lifecycle == JobLifecycle::Open
                    && **destination == JobDestination(JobEndpoint::AnyPublicStorage)
                    && **amount
                        == JobResourceAmount {
                            resource: test_id("sticks"),
                            amount: 8,
                        }
            })
            .count()
    };
    assert_eq!(open_stick_jobs, 1);

    {
        let world = app.world_mut();
        let settlement = world
            .query_filtered::<Entity, With<PlayerControlledSettlement>>()
            .single(world)
            .unwrap();
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("sticks"), 0);
    }

    run_jobs_update(&mut app);

    let open_stick_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &JobResourceAmount)>()
            .iter(world)
            .filter(|(kind, lifecycle, amount)| {
                **kind == JobKind::Harvest
                    && **lifecycle == JobLifecycle::Open
                    && amount.resource == test_id("sticks")
            })
            .count()
    };
    assert_eq!(open_stick_jobs, 0);
}

#[test]
fn harvest_jobs_include_outstanding_construction_demand_after_stock_targets_are_met() {
    let mut app = bootstrapped_gameplay_app();
    seed_bootstrapped_job_planning_runtime(app.world_mut());

    {
        let world = app.world_mut();
        let settlement = world
            .query_filtered::<Entity, With<PlayerControlledSettlement>>()
            .single(world)
            .unwrap();
        let mut settlement_entity = world.entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(test_id("sticks"), 12);
        targets.set(test_id("stone"), 0);
        targets.set_reserve_days(0);
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let mut query = world.query::<(
        &JobKind,
        &JobLifecycle,
        &JobResourceAmount,
        &JobPriorityInputs,
    )>();
    let jobs: Vec<_> = query
        .iter(world)
        .filter(|(kind, lifecycle, _, _)| {
            **kind == JobKind::Harvest && **lifecycle == JobLifecycle::Open
        })
        .map(|(_kind, _lifecycle, amount, priority)| (*amount, *priority))
        .collect();

    assert_eq!(jobs.len(), 3);
    assert!(jobs.iter().any(|(amount, priority)| {
        amount.resource == test_id("sticks") && amount.amount == 12 && priority.target_deficit == 12
    }));
    assert!(jobs.iter().any(|(amount, priority)| {
        amount.resource == test_id("stone") && amount.amount == 8 && priority.target_deficit == 8
    }));
    assert!(jobs.iter().any(|(amount, priority)| {
        amount.resource == test_id("barley_sheaf")
            && amount.amount == 4
            && priority.target_deficit == 4
    }));
}

#[test]
fn harvest_jobs_require_a_public_storage_destination() {
    let mut app = jobs_test_app();
    app.world_mut().spawn((
        WorldMap,
        NavigationGridBuilder::new(UVec2::new(8, 4), 1).build(),
    ));

    let settlement = app
        .world_mut()
        .spawn((
            SettlementBundle::new(SettlementId::new(9), "No Storage"),
            GridPosition::new(1, 1),
        ))
        .id();
    app.world_mut().spawn((
        CitizenBundle::new("Scout", settlement),
        GridPosition::new(2, 1),
    ));
    SettlementFixtureBuilder::existing(app.world_mut(), settlement).resource_node(
        GridPosition::new(4, 1),
        node_kinds::STICK_SCRUB,
        crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
        ResourceNodeStock::new(test_id("sticks"), 10),
    );
    {
        let mut targets = app
            .world_mut()
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("sticks"), 10);
        targets.set_reserve_days(0);
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let harvest_jobs = world
        .query::<(&JobKind, &JobLifecycle, Option<&JobBlockedBy>)>()
        .iter(world)
        .filter(|(kind, lifecycle, blocker)| {
            **kind == JobKind::Harvest
                && **lifecycle == JobLifecycle::Blocked
                && *blocker
                    == Some(&JobBlockedBy(JobBlocker::DestinationFull {
                        destination: JobEndpoint::AnyPublicStorage,
                    }))
        })
        .count();

    assert_eq!(harvest_jobs, 1);

    SettlementFixtureBuilder::existing(app.world_mut(), settlement)
        .public_storage(GridPosition::new(2, 1), 16);

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let harvest_jobs = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &BelongsToSettlement,
            &JobResourceAmount,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, belongs_to, amount)| {
            **kind == JobKind::Harvest
                && **lifecycle == JobLifecycle::Open
                && belongs_to.settlement() == settlement
                && amount.resource == test_id("sticks")
        })
        .count();

    assert_eq!(harvest_jobs, 1);
}

#[test]
fn undiscovered_fishing_spots_do_not_generate_harvest_jobs() {
    let mut app = jobs_test_app();

    let navigation = NavigationGridBuilder::new(UVec2::new(5, 5), 1)
        .terrain_rect(GridRect::new(1, 1, 3, 3), TerrainRegistry::shared().water())
        .build();
    app.world_mut().spawn((WorldMap, navigation));

    let settlement = app
        .world_mut()
        .spawn((
            SettlementBundle::new(SettlementId::new(1), "Alpha"),
            crate::gameplay::settlement::SettlementResourceTargets::default(),
        ))
        .id();
    app.world_mut().spawn((
        crate::gameplay::settlement::StarterStashBundle::new(settlement),
        GridPosition::new(0, 0),
        StorageAccess::Public,
    ));
    app.world_mut().spawn((
        CitizenBundle::new("Cora", settlement),
        GridPosition::new(0, 0),
    ));
    SettlementFixtureBuilder::existing(app.world_mut(), settlement).resource_node(
        GridPosition::new(2, 2),
        node_kinds::FISHING_SPOT,
        crate::gameplay::economy::test_harvest_access_requirement("shoreline_bank"),
        ResourceNodeStock::new(test_id("raw_fish"), 6),
    );
    crate::gameplay::world::testing::exploration::discover_cells_for_tests(
        app.world_mut(),
        [GridPosition::new(0, 0)],
    );
    {
        let mut targets = app
            .world_mut()
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("raw_fish"), 6);
        targets.set_reserve_days(0);
    }

    run_jobs_update(&mut app);

    let harvest_jobs = harvest_job_snapshots(&mut app, settlement)
        .into_iter()
        .filter(|job| {
            matches!(
                job.lifecycle,
                JobLifecycle::Open | JobLifecycle::Claimed | JobLifecycle::Blocked
            ) && job
                .resource_amount
                .is_some_and(|amount| amount.resource == test_id("raw_fish"))
        })
        .count();

    assert_eq!(harvest_jobs, 0);
}

#[test]
fn discovered_fishing_spots_without_a_reachable_bank_generate_blocked_harvest_jobs() {
    let mut app = jobs_test_app();

    let navigation = NavigationGridBuilder::new(UVec2::new(5, 5), 1)
        .terrain_rect(GridRect::new(1, 1, 3, 3), TerrainRegistry::shared().water())
        .build();
    app.world_mut().spawn((WorldMap, navigation));

    let settlement = app
        .world_mut()
        .spawn((
            SettlementBundle::new(SettlementId::new(1), "Alpha"),
            crate::gameplay::settlement::SettlementResourceTargets::default(),
        ))
        .id();
    app.world_mut().spawn((
        crate::gameplay::settlement::StarterStashBundle::new(settlement),
        GridPosition::new(0, 0),
        StorageAccess::Public,
    ));
    app.world_mut().spawn((
        CitizenBundle::new("Cora", settlement),
        GridPosition::new(0, 0),
    ));
    SettlementFixtureBuilder::existing(app.world_mut(), settlement).resource_node(
        GridPosition::new(2, 2),
        node_kinds::FISHING_SPOT,
        crate::gameplay::economy::test_harvest_access_requirement("shoreline_bank"),
        ResourceNodeStock::new(test_id("raw_fish"), 6),
    );
    crate::gameplay::world::testing::exploration::discover_cells_for_tests(
        app.world_mut(),
        [GridPosition::new(2, 2)],
    );
    {
        let mut targets = app
            .world_mut()
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("raw_fish"), 6);
        targets.set_reserve_days(0);
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let mut query = world.query::<(&JobKind, &JobLifecycle, Option<&JobBlockedBy>)>();
    let harvest_jobs = query
        .iter(world)
        .filter(|(kind, lifecycle, blocker)| {
            **kind == JobKind::Harvest
                && **lifecycle == JobLifecycle::Blocked
                && blocker.is_some_and(|job_blocked_by| {
                    matches!(
                        job_blocked_by.0,
                        JobBlocker::RouteUnavailable {
                            destination: JobEndpoint::AnyPublicStorage,
                            ..
                        }
                    )
                })
        })
        .count();

    assert_eq!(harvest_jobs, 1);
}

#[test]
fn material_sources_without_a_reachable_approach_generate_blocked_harvest_jobs() {
    let mut app = jobs_test_app();

    let blocked_approach_cells = [
        GridPosition::new(1, 1),
        GridPosition::new(2, 1),
        GridPosition::new(3, 1),
        GridPosition::new(1, 2),
        GridPosition::new(3, 2),
        GridPosition::new(1, 3),
        GridPosition::new(2, 3),
        GridPosition::new(3, 3),
    ];
    let navigation = NavigationGridBuilder::new(UVec2::new(5, 5), 1)
        .building_cells(&blocked_approach_cells)
        .build();
    app.world_mut().spawn((WorldMap, navigation));

    let settlement = app
        .world_mut()
        .spawn((
            SettlementBundle::new(SettlementId::new(1), "Alpha"),
            crate::gameplay::settlement::SettlementResourceTargets::default(),
        ))
        .id();
    app.world_mut().spawn((
        crate::gameplay::settlement::StarterStashBundle::new(settlement),
        GridPosition::new(0, 0),
        StorageAccess::Public,
    ));
    app.world_mut().spawn((
        CitizenBundle::new("Cora", settlement),
        GridPosition::new(0, 0),
    ));
    SettlementFixtureBuilder::existing(app.world_mut(), settlement).resource_node(
        GridPosition::new(2, 2),
        node_kinds::STONE_OUTCROP_HARVEST,
        crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
        ResourceNodeStock::new(test_id("stone"), 10),
    );
    {
        let mut targets = app
            .world_mut()
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("stone"), 10);
        targets.set_reserve_days(0);
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let mut query = world.query::<(&JobKind, &JobLifecycle, Option<&JobBlockedBy>)>();
    let harvest_jobs = query
        .iter(world)
        .filter(|(kind, lifecycle, blocker)| {
            **kind == JobKind::Harvest
                && **lifecycle == JobLifecycle::Blocked
                && blocker.is_some_and(|job_blocked_by| {
                    matches!(
                        job_blocked_by.0,
                        JobBlocker::RouteUnavailable {
                            destination: JobEndpoint::AnyPublicStorage,
                            ..
                        }
                    )
                })
        })
        .count();

    assert_eq!(harvest_jobs, 1);
}

#[test]
fn manually_targeted_barley_sheaf_generates_harvest_jobs_when_a_patch_exists() {
    let mut app = jobs_test_app();
    let settlement = {
        let world = app.world_mut();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 4), 1).build(),
        ));
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(131), "Barley Harvest");
        let settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        let _ = fixture.public_storage(GridPosition::new(2, 1), 16);
        let _ = fixture.resource_node(
            GridPosition::new(4, 1),
            node_kinds::WILD_BARLEY_PATCH,
            crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            ResourceNodeStock::new(test_id("barley_sheaf"), 6),
        );
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("barley_sheaf"), 4);
        targets.set_reserve_days(0);
        settlement
    };

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let barley_jobs = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &BelongsToSettlement,
            &JobResourceAmount,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, belongs_to, amount)| {
            **kind == JobKind::Harvest
                && matches!(**lifecycle, JobLifecycle::Open | JobLifecycle::Claimed)
                && belongs_to.settlement() == settlement
                && amount.resource == test_id("barley_sheaf")
                && amount.amount == 4
        })
        .count();

    assert_eq!(barley_jobs, 1);
}

#[test]
fn catalog_default_barley_target_generates_public_stock_harvest_jobs() {
    let mut app = jobs_test_app();
    let settlement = {
        let world = app.world_mut();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 4), 1).build(),
        ));
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(132), "Barley Reserve");
        let settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        let _ = fixture.public_storage(GridPosition::new(2, 1), 16);
        let _ = fixture.resource_node(
            GridPosition::new(4, 1),
            node_kinds::WILD_BARLEY_PATCH,
            crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            ResourceNodeStock::new(test_id("barley_sheaf"), 6),
        );
        settlement
    };
    install_catalog_resource_targets(&mut app, settlement);
    {
        let mut targets = app
            .world_mut()
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set_reserve_days(0);
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let barley_jobs = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &BelongsToSettlement,
            &JobDestination,
            &JobResourceAmount,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, belongs_to, destination, amount)| {
            **kind == JobKind::Harvest
                && matches!(**lifecycle, JobLifecycle::Open | JobLifecycle::Claimed)
                && belongs_to.settlement() == settlement
                && **destination == JobDestination(JobEndpoint::AnyPublicStorage)
                && amount.resource == test_id("barley_sheaf")
                && amount.amount == 4
        })
        .count();

    assert_eq!(barley_jobs, 1);
}

#[test]
fn regrowing_harvest_jobs_reopen_when_source_stock_returns() {
    let mut app = jobs_test_app();
    let (settlement, facet) = {
        let world = app.world_mut();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 4), 1).build(),
        ));
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(130), "Regrowing Harvest");
        let settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        let _ = fixture.public_storage(GridPosition::new(2, 1), 16);
        let root = fixture.resource_node_with_facets(
            GridPosition::new(4, 1),
            node_kinds::STICK_SCRUB,
            &[crate::gameplay::world::HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("sticks"), 0),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: Some(ResourceNodeRenewal::new(
                    4,
                    1,
                    GameTimeDuration::from_hours(24),
                )),
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            }],
        );
        let facet = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
            world,
            |resolver| resolver.harvest_source_primary_facet_entity(root),
        )
        .expect("regrowing harvest node should expose a facet");
        crate::gameplay::world::testing::exploration::reveal_entire_world_for_tests(world);
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("sticks"), 1);
        targets.set_reserve_days(0);
        (settlement, facet)
    };

    run_jobs_update(&mut app);

    let blocked_job = harvest_job_snapshots(&mut app, settlement)
        .into_iter()
        .find(|job| {
            job.is_blocked()
                && job
                    .resource_amount
                    .is_some_and(|amount| amount.resource == test_id("sticks"))
                && job.blocker()
                    == Some(JobBlocker::SourceRegrowing {
                        source: JobEndpoint::Entity(facet),
                    })
        })
        .expect("regrowing harvest jobs should stay blocked until stock returns");
    assert_eq!(
        blocked_job.blocker_wakeups,
        Some(JobBlockerWakeups::for_blocker(
            JobBlocker::SourceRegrowing {
                source: JobEndpoint::Entity(facet),
            }
        ))
    );

    app.world_mut()
        .entity_mut(facet)
        .insert(ResourceNodeStock::new(test_id("sticks"), 2));

    run_jobs_update(&mut app);

    let reopened_job = harvest_job_snapshots(&mut app, settlement)
        .into_iter()
        .find(|job| {
            job.reopened_from(&blocked_job)
                && job
                    .resource_amount
                    .is_some_and(|amount| amount.resource == test_id("sticks"))
        })
        .expect("regrowing harvest jobs should reopen when stock returns");
    assert!(matches!(
        reopened_job.lifecycle,
        JobLifecycle::Open | JobLifecycle::Claimed
    ));
}
