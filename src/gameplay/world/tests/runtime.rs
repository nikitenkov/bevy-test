use super::support::bootstrap::bootstrapped_gameplay_app;
use super::support::runtime::run_fixed_step_with_runtime_invariants;
use crate::gameplay::construction::prelude::ConstructionTarget;
use crate::gameplay::economy::{
    AuthoredRenewalSpec, HarvestAccessRequirement, HarvestWorkProfile, Inventory,
    ResourceNodeRenewal, ResourceNodeStock, SeasonalNodeProfile, SeasonalNodeState,
    authored_storage_access, storage_access_role_ids,
};
use crate::gameplay::jobs::{JobKind, JobLifecycle};
use crate::gameplay::settlement::{
    Building, BuildingBundle, ConstructionSite, ConstructionSiteBundle, PlayerControlledSettlement,
    SettlementId,
};
use crate::gameplay::testing::harness::ScheduledAppBuilder;
use crate::gameplay::testing::runtime::RuntimeInvariantPolicy;
use crate::gameplay::testing::runtime::{TestAppBuilder, run_fixed_steps, step_driver_with_policy};
use crate::gameplay::world::{
    ExplorationPresentationMode, FaunaHabitat, FaunaWaterAccess, ForestLifecycleStage,
    ForestStandRecoveryProfile, ForestStandRecoverySchedule, ForestStandRecoveryState, GameTime,
    GameTimeDuration, GridPosition, GridRect, HarvestFacetOf, NavigationBlocker, NavigationGrid,
    PendingWholeNodeRespawn, ResourceNode, ResourceNodeBlockerOptions,
    ResourceNodeHarvestAccessState, SpatialIndex, TerrainCell, TerrainRegistry, Wildlife,
    WorldExplorationPolicy, WorldExplorationState, WorldMap, WorldPlugin, WorldSeasonState,
    resource_node_blocker,
};
use crate::prelude::*;

fn navigation_sync_test_app() -> (App, Entity) {
    let mut app = App::new();
    app.insert_resource(crate::gameplay::construction::test_construction_catalog());
    let resource_catalog = crate::gameplay::economy::ResourceCatalog::load_from_assets()
        .expect("navigation sync tests should load the resource catalog");
    let node_catalog = crate::gameplay::economy::NodeCatalog::load_from_assets(&resource_catalog)
        .expect("navigation sync tests should load the node catalog");
    app.insert_resource(resource_catalog);
    app.insert_resource(node_catalog);
    app.add_plugins(MinimalPlugins);
    app.add_plugins(crate::gameplay::world::runtime::WorldRuntimePlugin);
    app.world_mut()
        .spawn((WorldMap, NavigationGrid::new(UVec2::new(16, 16), 1)));
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(99), "Runtime Test"))
        .id();
    (app, settlement)
}

#[test]
fn world_plugin_installs_exploration_runtime_and_syncs_map_dimensions() {
    let mut app = App::new();
    app.insert_resource(crate::gameplay::construction::test_construction_catalog());
    app.add_plugins(MinimalPlugins).add_plugins(WorldPlugin);
    app.insert_resource(GameTime::default());
    app.insert_resource(WorldSeasonState::default());
    app.world_mut()
        .spawn((WorldMap, NavigationGrid::new(UVec2::new(16, 16), 1)));

    app.world_mut().run_schedule(FixedUpdate);

    assert!(app.is_plugin_added::<crate::gameplay::world::WorldExplorationRuntimePlugin>());
    assert!(app.world().contains_resource::<WorldExplorationPolicy>());
    assert_eq!(
        *app.world().resource::<ExplorationPresentationMode>(),
        ExplorationPresentationMode::Normal
    );
    assert_eq!(
        app.world().resource::<WorldExplorationState>().dimensions(),
        UVec2::new(16, 16)
    );
}

#[test]
fn exploration_presentation_mode_defaults_to_normal() {
    assert_eq!(
        ExplorationPresentationMode::default(),
        ExplorationPresentationMode::Normal
    );
}

#[test]
fn exploration_presentation_mode_toggle_helpers_round_trip() {
    let mut mode = ExplorationPresentationMode::default();
    assert!(!mode.is_debug_full_vision());

    mode.toggle();
    assert_eq!(mode, ExplorationPresentationMode::DebugFullVision);
    assert!(mode.is_debug_full_vision());

    mode.set_debug_full_vision(false);
    assert_eq!(mode, ExplorationPresentationMode::Normal);
    assert!(!mode.is_debug_full_vision());

    mode.set_debug_full_vision(true);
    assert_eq!(mode, ExplorationPresentationMode::DebugFullVision);
    assert!(mode.is_debug_full_vision());
}

fn indexed_entities(world: &World, position: GridPosition, radius: u32) -> Vec<Entity> {
    world
        .resource::<SpatialIndex>()
        .query_range(position.coords(), radius)
        .collect()
}

fn test_forest_stand_recovery_profile(
    target_density_per_100_cells: u16,
    candidate_cells: impl Into<Box<[GridPosition]>>,
) -> ForestStandRecoveryProfile {
    ForestStandRecoveryProfile::new(
        crate::gameplay::catalog::vanilla_ids::node_kinds::TIMBER_TREE,
        "temperate_test_stand",
        target_density_per_100_cells,
        crate::gameplay::world::bootstrap::ForestStandRegenerationBias::Balanced,
        ForestStandRecoverySchedule::new(
            GameTimeDuration::from_hours(84),
            GameTimeDuration::from_hours(84),
        ),
        candidate_cells,
        crate::gameplay::world::WholeNodeRespawnTemplate::new(
            crate::gameplay::economy::WholeNodeRespawnPolicy::new(GameTimeDuration::from_hours(
                168,
            )),
            [crate::gameplay::world::HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("wood_logs"), 2),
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
        ),
    )
}

fn spawn_test_wildlife(world: &mut World, habitat: GridRect) -> Entity {
    world
        .spawn((
            Wildlife,
            crate::gameplay::ai::LifeState::Alive,
            FaunaHabitat(habitat),
            FaunaWaterAccess(habitat),
            GridPosition::new(habitat.min.x, habitat.min.y),
        ))
        .id()
}

#[test]
fn stump_stage_resource_node_does_not_block_navigation() {
    let (mut app, _) = navigation_sync_test_app();
    let position = GridPosition::new(3, 3);
    app.world_mut().spawn((
        ResourceNode,
        position,
        crate::gameplay::catalog::vanilla_ids::node_kinds::TIMBER_TREE,
        ForestLifecycleStage::Stump,
    ));

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();
    assert_eq!(navigation.get(position), Some(TerrainCell::Walkable));
}

#[test]
fn mature_stage_resource_node_blocks_navigation() {
    let (mut app, _) = navigation_sync_test_app();
    let position = GridPosition::new(3, 3);
    let _ = crate::gameplay::world::runtime::spawn_resource_node(
        app.world_mut(),
        position,
        crate::gameplay::catalog::vanilla_ids::node_kinds::TIMBER_TREE,
        &[crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("wood_logs"), 2),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
        crate::gameplay::world::Season::Spring,
        None,
        Some(crate::gameplay::economy::WholeNodeRespawnPolicy::new(
            GameTimeDuration::from_hours(168),
        )),
    );

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();
    assert_eq!(
        navigation.get(position),
        Some(TerrainCell::Blocked(NavigationBlocker::ResourceNode))
    );
}

#[test]
fn world_plugin_refreshes_spatial_index_after_entity_moves() {
    let mut harness = ScheduledAppBuilder::new()
        .without_runtime_invariants()
        .configure_app(|app| {
            app.insert_resource(crate::gameplay::construction::test_construction_catalog());
        })
        .with_plugins(WorldPlugin)
        .build_gameplay_loop_harness();
    let start = GridPosition::new(1, 1);
    let destination = GridPosition::new(9, 9);
    let entity = harness.world_mut().spawn(start).id();

    harness.run_authoritative_fixed_step(TestAppBuilder::TEST_FIXED_TIMESTEP);

    assert!(indexed_entities(harness.world(), start, 0).contains(&entity));
    assert!(!indexed_entities(harness.world(), destination, 0).contains(&entity));

    harness.world_mut().entity_mut(entity).insert(destination);
    harness.run_authoritative_fixed_step(TestAppBuilder::TEST_FIXED_TIMESTEP);

    assert!(!indexed_entities(harness.world(), start, 0).contains(&entity));
    assert!(indexed_entities(harness.world(), destination, 0).contains(&entity));
}

#[test]
fn navigation_grid_refresh_tracks_runtime_sites_and_buildings() {
    let mut app = bootstrapped_gameplay_app();

    let world = app.world_mut();
    let settlement = world
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(world)
        .unwrap();

    world.spawn((
        BuildingBundle::new(
            settlement,
            crate::gameplay::world::tests::support::building_kind("storage_hut"),
        ),
        GridPosition::new(14, 10),
    ));
    world.spawn((
        ConstructionSiteBundle::new(settlement),
        GridPosition::new(16, 10),
        ConstructionTarget(crate::gameplay::world::tests::support::building_content_id(
            "crafters_hut",
        )),
    ));

    run_fixed_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();

    assert_eq!(
        navigation.get(GridPosition::new(14, 10)),
        Some(TerrainCell::Blocked(NavigationBlocker::Building))
    );
    assert_eq!(
        navigation.get(GridPosition::new(15, 11)),
        Some(TerrainCell::Blocked(NavigationBlocker::Building))
    );
    assert_eq!(
        navigation.get(GridPosition::new(16, 10)),
        Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
    );
    assert_eq!(
        navigation.get(GridPosition::new(17, 11)),
        Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
    );
}

#[test]
fn moving_live_harvest_nodes_onto_blocked_terrain_cancels_jobs() {
    let mut app = bootstrapped_gameplay_app();
    crate::gameplay::jobs::seed_bootstrapped_job_planning_runtime(app.world_mut());

    let blocked_position = GridPosition::new(46, 40);
    let terrain_registry = TerrainRegistry::shared();
    let (source, owner, stock, access, renewal, seasonal_state) = {
        let world = app.world_mut();
        let navigation = world
            .query_filtered::<&NavigationGrid, With<WorldMap>>()
            .single(world)
            .unwrap()
            .clone();
        assert_eq!(
            navigation.get(blocked_position),
            Some(TerrainCell::Blocked(NavigationBlocker::Terrain(
                terrain_registry.water()
            )))
        );
        let open_sources = world
            .query::<(&JobKind, &JobLifecycle, &JobSource)>()
            .iter(world)
            .filter_map(|(kind, lifecycle, source)| {
                if *kind != JobKind::Harvest || *lifecycle != JobLifecycle::Open {
                    return None;
                }
                let JobEndpoint::Entity(source) = source.0 else {
                    return None;
                };
                Some(source)
            })
            .collect::<Vec<_>>();
        let source = open_sources
            .into_iter()
            .find(|source| {
                world
                    .get::<ResourceNodeStock>(*source)
                    .is_some_and(|stock| stock.resource() != test_id("raw_fish"))
            })
            .expect("bootstrapped world should expose a non-fishing harvest job");
        let owner = world
            .get::<HarvestFacetOf>(source)
            .expect("harvest jobs should source a harvest facet")
            .owner();
        let position = *world
            .get::<GridPosition>(owner)
            .expect("harvest facet owner should expose a grid position");
        let stock = world
            .get::<ResourceNodeStock>(source)
            .copied()
            .expect("harvest facet should expose stock");
        let access = world
            .get::<HarvestAccessRequirement>(source)
            .copied()
            .expect("harvest facet should expose an access requirement");
        let renewal = world.get::<ResourceNodeRenewal>(source).copied();
        let seasonal_state = world.get::<SeasonalNodeState>(source).copied();
        assert!(
            resource_node_blocker(
                &navigation,
                ResourceNodeHarvestAccessState::new(
                    position,
                    stock,
                    access,
                    renewal,
                    seasonal_state,
                ),
                ResourceNodeBlockerOptions::new(),
            )
            .is_none()
        );
        world.entity_mut(owner).insert(blocked_position);
        (source, owner, stock, access, renewal, seasonal_state)
    };

    run_fixed_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap()
        .clone();
    assert!(
        resource_node_blocker(
            &navigation,
            ResourceNodeHarvestAccessState::new(
                blocked_position,
                stock,
                access,
                renewal,
                seasonal_state,
            ),
            ResourceNodeBlockerOptions::new(),
        )
        .is_some()
    );
    assert_eq!(world.get::<GridPosition>(owner), Some(&blocked_position));
    let open_jobs_for_source = world
        .query::<(&JobKind, &JobLifecycle, &JobSource)>()
        .iter(world)
        .filter(|(kind, lifecycle, job_source)| {
            **kind == JobKind::Harvest
                && **lifecycle == JobLifecycle::Open
                && **job_source == JobSource(JobEndpoint::Entity(source))
        })
        .count();
    assert_eq!(open_jobs_for_source, 0);
}

#[test]
fn moving_runtime_buildings_repositions_dynamic_blockers_incrementally() {
    let (mut app, settlement) = navigation_sync_test_app();
    let building = app
        .world_mut()
        .spawn((
            BuildingBundle::new(
                settlement,
                crate::gameplay::world::tests::support::building_kind("storage_hut"),
            ),
            GridPosition::new(1, 1),
            Inventory::default(),
            authored_storage_access(storage_access_role_ids::PUBLIC_STORAGE),
        ))
        .id();

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    {
        let world = app.world_mut();
        let navigation = world
            .query_filtered::<&NavigationGrid, With<WorldMap>>()
            .single(world)
            .unwrap();
        assert_eq!(
            navigation.get(GridPosition::new(1, 1)),
            Some(TerrainCell::Blocked(NavigationBlocker::Building))
        );
        assert_eq!(
            navigation.get(GridPosition::new(2, 2)),
            Some(TerrainCell::Blocked(NavigationBlocker::Building))
        );
    }

    app.world_mut()
        .entity_mut(building)
        .insert(GridPosition::new(6, 1));
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();
    assert_eq!(
        navigation.get(GridPosition::new(1, 1)),
        Some(TerrainCell::Walkable)
    );
    assert_eq!(
        navigation.get(GridPosition::new(2, 2)),
        Some(TerrainCell::Walkable)
    );
    assert_eq!(
        navigation.get(GridPosition::new(6, 1)),
        Some(TerrainCell::Blocked(NavigationBlocker::Building))
    );
    assert_eq!(
        navigation.get(GridPosition::new(7, 2)),
        Some(TerrainCell::Blocked(NavigationBlocker::Building))
    );
}

#[test]
fn removing_runtime_sites_clears_dynamic_blockers_incrementally() {
    let (mut app, settlement) = navigation_sync_test_app();
    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(crate::gameplay::world::tests::support::building_content_id(
                "campfire",
            )),
            GridPosition::new(4, 4),
        ))
        .id();

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    {
        let world = app.world_mut();
        let navigation = world
            .query_filtered::<&NavigationGrid, With<WorldMap>>()
            .single(world)
            .unwrap();
        assert_eq!(
            navigation.get(GridPosition::new(4, 4)),
            Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
        );
    }

    app.world_mut().despawn(site);
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();
    assert_eq!(
        navigation.get(GridPosition::new(4, 4)),
        Some(TerrainCell::Walkable)
    );
}

#[test]
fn adding_and_immediately_removing_runtime_sites_leaves_navigation_walkable() {
    let (mut app, settlement) = navigation_sync_test_app();
    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(crate::gameplay::world::tests::support::building_content_id(
                "campfire",
            )),
            GridPosition::new(4, 4),
        ))
        .id();
    app.world_mut().despawn(site);

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();
    assert_eq!(
        navigation.get(GridPosition::new(4, 4)),
        Some(TerrainCell::Walkable)
    );
}

#[test]
fn occupying_resource_nodes_block_navigation_until_depleted_cleanup_despawns_them() {
    let mut app = ScheduledAppBuilder::new()
        .configure_app(|app| {
            app.insert_resource(crate::gameplay::construction::test_construction_catalog());
        })
        .with_plugins((
            crate::gameplay::world::runtime::WorldRuntimePlugin,
            crate::gameplay::economy::EconomyPlugin,
        ))
        .build();
    let tree_position = GridPosition::new(5, 5);
    let tree = {
        let world = app.world_mut();
        world.spawn((WorldMap, NavigationGrid::new(UVec2::new(12, 12), 1)));
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(123), "Trees");
        fixture.authored_resource_node(tree_position, "timber_tree", 2)
    };

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    {
        let world = app.world_mut();
        let navigation = world
            .query_filtered::<&NavigationGrid, With<WorldMap>>()
            .single(world)
            .unwrap()
            .clone();
        assert_eq!(
            navigation.get(tree_position),
            Some(TerrainCell::Blocked(NavigationBlocker::ResourceNode))
        );
        let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
            world,
            |resolver| resolver.harvest_source_state_for_resource(tree, test_id("wood_logs")),
        )
        .expect("timber tree should expose a wood-log harvest facet");
        assert!(
            source
                .primary_facet()
                .blocker_with_access_rules(
                    &HarvestAccessRuleRegistry::default(),
                    &navigation,
                    tree_position,
                )
                .is_none(),
            "adjacent-walkable access should keep neighboring approach cells usable"
        );
    }

    {
        let world = app.world_mut();
        let facets = world
            .entity(tree)
            .get::<crate::gameplay::world::HarvestFacets>()
            .expect("tree should own a harvest facet")
            .iter()
            .collect::<Vec<_>>();
        for facet in facets {
            world
                .entity_mut(facet)
                .insert(ResourceNodeStock::new(test_id("wood_logs"), 0));
        }
    }

    app.update();
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let world = app.world_mut();
    assert!(world.get_entity(tree).is_err());
    let pending_respawn = world
        .query::<&PendingWholeNodeRespawn>()
        .single(world)
        .expect("depleted timber trees should leave a pending regrowth record");
    let stump = pending_respawn
        .predecessor_stump()
        .expect("forest-staged regrowth should preserve a stump predecessor");
    assert_eq!(pending_respawn.position(), tree_position);
    assert_eq!(
        pending_respawn.kind(),
        crate::gameplay::catalog::vanilla_ids::node_kinds::TIMBER_TREE
    );
    assert_eq!(
        pending_respawn.respawn_forest_stage(),
        Some(ForestLifecycleStage::Sapling)
    );
    assert_eq!(
        pending_respawn.due_time(),
        GameTime::default().advance_by_duration(GameTimeDuration::from_hours(84))
    );
    assert_eq!(
        pending_respawn.respawn_template().facet_templates().len(),
        1
    );
    assert_eq!(
        pending_respawn.respawn_template().facet_templates()[0].stock,
        ResourceNodeStock::new(test_id("wood_logs"), 2)
    );
    assert_eq!(world.get::<GridPosition>(stump), Some(&tree_position));
    assert_eq!(
        world.get::<ForestLifecycleStage>(stump),
        Some(&ForestLifecycleStage::Stump)
    );
    assert!(
        world
            .get::<crate::gameplay::world::HarvestFacets>(stump)
            .is_none()
    );
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();
    assert_eq!(navigation.get(tree_position), Some(TerrainCell::Walkable));
}

#[test]
fn pending_timber_regrowth_respawns_only_after_authored_delay() {
    let mut app = ScheduledAppBuilder::new()
        .without_runtime_invariants()
        .configure_app(|app| {
            app.insert_resource(crate::gameplay::construction::test_construction_catalog());
            app.insert_resource(GameTime::default());
        })
        .with_plugins(crate::gameplay::world::runtime::WorldRuntimePlugin)
        .with_plugins(crate::gameplay::economy::EconomyPlugin)
        .build();

    let tree_position = GridPosition::new(5, 4);
    let tree = {
        let world = app.world_mut();
        world.spawn((WorldMap, NavigationGrid::new(UVec2::new(12, 12), 1)));
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(124), "Trees");
        fixture.authored_resource_node(tree_position, "timber_tree", 2)
    };

    let facet = app
        .world_mut()
        .get::<crate::gameplay::world::HarvestFacets>(tree)
        .and_then(|facets| facets.first())
        .expect("timber tree should own a harvest facet");
    app.world_mut()
        .entity_mut(facet)
        .insert(ResourceNodeStock::new(test_id("wood_logs"), 0));

    app.update();

    // --- Phase 1: Mature -> Stump (immediate), then PendingWholeNodeRespawn(Sapling) at +84h ---
    let (stump_pending_entity, stump_pending_snapshot) = {
        let world = app.world_mut();
        world
            .query::<(Entity, &PendingWholeNodeRespawn)>()
            .single(world)
            .map(|(entity, pending)| (entity, pending.clone()))
            .expect("cleanup should create a pending regrowth record targeting Sapling")
    };
    assert_eq!(
        stump_pending_snapshot.respawn_forest_stage(),
        Some(ForestLifecycleStage::Sapling),
        "first pending record should target Sapling stage"
    );
    assert_eq!(
        stump_pending_snapshot.due_time(),
        GameTime::default().advance_by_duration(GameTimeDuration::from_hours(84)),
        "first pending record due time should equal authored stump_duration (84 h)"
    );
    let stump = stump_pending_snapshot
        .predecessor_stump()
        .expect("forest regrowth should retain a stump predecessor");
    assert_eq!(
        app.world_mut().get::<ForestLifecycleStage>(stump),
        Some(&ForestLifecycleStage::Stump)
    );

    // Before the stump_duration elapses nothing should change.
    *app.world_mut().resource_mut::<GameTime>() =
        GameTime::default().advance_by_duration(GameTimeDuration::from_hours(83));
    app.update();

    {
        let world = app.world_mut();
        assert!(
            world.get_entity(tree).is_err(),
            "original tree should remain despawned"
        );
        assert!(
            world.get_entity(stump).is_ok(),
            "stump should still exist before 84 h"
        );
        assert!(
            world.get_entity(stump_pending_entity).is_ok(),
            "stump pending record should still exist before 84 h"
        );
    }

    // --- Phase 2: Stump -> Sapling at 84h ---
    *app.world_mut().resource_mut::<GameTime>() = stump_pending_snapshot.due_time();
    app.update();

    let (sapling_entity, sapling_pending_entity, sapling_pending_snapshot) = {
        let world = app.world_mut();
        // Stump pending should be gone; a new sapling pending should exist.
        assert!(
            world.get_entity(stump_pending_entity).is_err(),
            "stump pending record should be consumed after 84 h"
        );
        assert!(
            world.get_entity(stump).is_err(),
            "stump entity should be despawned after stump_duration elapses"
        );
        let (sapling_pending_entity, pending) = world
            .query::<(Entity, &PendingWholeNodeRespawn)>()
            .single(world)
            .map(|(e, p)| (e, p.clone()))
            .expect("regrowth should create a new pending record targeting Mature");
        assert_eq!(
            pending.respawn_forest_stage(),
            Some(ForestLifecycleStage::Mature),
            "second pending record should target Mature stage"
        );
        assert_eq!(
            pending.due_time(),
            stump_pending_snapshot
                .due_time()
                .advance_by_duration(GameTimeDuration::from_hours(84)),
            "second pending record due time should equal stump_due + sapling_duration (84 h)"
        );
        let sapling = pending
            .predecessor_stump()
            .expect("sapling pending should reference the sapling as predecessor");
        assert_eq!(
            world.get::<ForestLifecycleStage>(sapling),
            Some(&ForestLifecycleStage::Sapling),
            "predecessor entity should carry Sapling stage"
        );
        assert!(
            world
                .get::<crate::gameplay::world::HarvestFacets>(sapling)
                .is_none(),
            "sapling should not carry harvest facets"
        );
        (sapling, sapling_pending_entity, pending)
    };

    // Before sapling_duration elapses nothing should change.
    *app.world_mut().resource_mut::<GameTime>() = stump_pending_snapshot
        .due_time()
        .advance_by_duration(GameTimeDuration::from_hours(83));
    app.update();

    {
        let world = app.world_mut();
        assert!(
            world.get_entity(sapling_entity).is_ok(),
            "sapling should still exist before 168 h"
        );
        assert!(
            world.get_entity(sapling_pending_entity).is_ok(),
            "sapling pending record should still exist before 168 h"
        );
    }

    // --- Phase 3: Sapling -> Mature at 168h ---
    *app.world_mut().resource_mut::<GameTime>() = sapling_pending_snapshot.due_time();
    app.update();
    // Run a fixed step (without invariant checks since this test uses a minimal app) so the
    // navigation sync picks up the respawned mature tree.
    step_driver_with_policy(&mut app, RuntimeInvariantPolicy::Ignore)
        .run_authoritative_fixed_steps(1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let world = app.world_mut();
    assert!(
        world.get_entity(sapling_pending_entity).is_err(),
        "sapling pending record should be consumed after 168 h"
    );
    assert!(
        world.get_entity(sapling_entity).is_err(),
        "sapling should be despawned when maturing"
    );
    let respawned_tree = world
        .query_filtered::<(
            Entity,
            &GridPosition,
            &crate::gameplay::economy::ResourceNodeKind,
            &ForestLifecycleStage,
            &crate::gameplay::world::HarvestFacets,
            &crate::gameplay::world::WholeNodeRespawnTemplate,
        ), With<crate::gameplay::world::ResourceNode>>()
        .iter(world)
        .find_map(
            |(entity, position, kind, stage, facets, respawn_template)| {
                (*position == tree_position
                    && *kind == crate::gameplay::catalog::vanilla_ids::node_kinds::TIMBER_TREE)
                    .then_some((entity, *stage, facets.first()?, respawn_template.clone()))
            },
        )
        .expect("timber tree should respawn once its due time is reached");
    let expected_facet = stump_pending_snapshot.respawn_template().facet_templates()[0];
    let respawned_facet = respawned_tree.2;
    assert_ne!(respawned_tree.0, tree);
    assert_eq!(
        respawned_tree.3.policy(),
        stump_pending_snapshot.respawn_template().policy()
    );
    assert_eq!(respawned_tree.1, ForestLifecycleStage::Mature);
    assert_eq!(
        world.get::<ResourceNodeStock>(respawned_facet).copied(),
        Some(expected_facet.stock)
    );
    assert_eq!(
        world
            .get::<HarvestAccessRequirement>(respawned_facet)
            .copied(),
        Some(expected_facet.access)
    );
    assert_eq!(
        world.get::<ResourceNodeRenewal>(respawned_facet).copied(),
        expected_facet.renewal
    );
    assert_eq!(
        world.get::<AuthoredRenewalSpec>(respawned_facet).copied(),
        expected_facet.authored_renewal_profile
    );
    assert_eq!(
        world.get::<SeasonalNodeProfile>(respawned_facet).copied(),
        expected_facet.seasonal_profile
    );
    let expected_seasonal_state = expected_facet
        .seasonal_profile
        .map(|profile| profile.state_for(world.resource::<GameTime>().season()));
    assert_eq!(
        world.get::<SeasonalNodeState>(respawned_facet).copied(),
        expected_seasonal_state
    );
    assert_eq!(
        world.get::<HarvestWorkProfile>(respawned_facet).copied(),
        expected_facet.harvest_work
    );
    // After the respawn and nav-sync fixed step, the respawned mature tree must
    // re-occupy the navigation cell as a ResourceNode blocker.
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();
    assert_eq!(
        navigation.get(tree_position),
        Some(TerrainCell::Blocked(NavigationBlocker::ResourceNode)),
        "respawned mature tree should re-block the navigation cell"
    );
}

#[test]
fn reclaimed_clearings_cancel_pending_timber_regrowth() {
    let mut app = ScheduledAppBuilder::new()
        .without_runtime_invariants()
        .configure_app(|app| {
            app.insert_resource(crate::gameplay::construction::test_construction_catalog());
            app.insert_resource(GameTime::default());
        })
        .with_plugins(crate::gameplay::world::runtime::WorldRuntimePlugin)
        .with_plugins(crate::gameplay::economy::EconomyPlugin)
        .build();

    let tree_position = GridPosition::new(5, 4);
    let (tree, settlement) = {
        let world = app.world_mut();
        world.spawn((WorldMap, NavigationGrid::new(UVec2::new(12, 12), 1)));
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(125), "Trees");
        let settlement = fixture.settlement();
        let tree = fixture.authored_resource_node(tree_position, "timber_tree", 2);
        (tree, settlement)
    };

    let facet = app
        .world_mut()
        .get::<crate::gameplay::world::HarvestFacets>(tree)
        .and_then(|facets| facets.first())
        .expect("timber tree should own a harvest facet");
    app.world_mut()
        .entity_mut(facet)
        .insert(ResourceNodeStock::new(test_id("wood_logs"), 0));

    app.update();

    let (pending_entity, due_time) = {
        let world = app.world_mut();
        world
            .query::<(Entity, &PendingWholeNodeRespawn)>()
            .single(world)
            .map(|(entity, pending)| (entity, pending.due_time()))
            .expect("cleanup should create a pending regrowth record")
    };
    let stump = {
        let world = app.world_mut();
        world
            .query::<&PendingWholeNodeRespawn>()
            .single(world)
            .expect("cleanup should leave a pending regrowth record")
            .predecessor_stump()
            .expect("forest regrowth should retain a stump predecessor")
    };

    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        let _ = fixture.construction_site("campfire", tree_position);
    }
    {
        let world = app.world_mut();
        world
            .query_filtered::<&mut NavigationGrid, With<WorldMap>>()
            .iter_mut(world)
            .next()
            .expect("world should expose at least one navigation grid")
            .apply_dynamic_cells(
                &[tree_position],
                crate::gameplay::world::DynamicBlocker::ConstructionSite,
            );
    }

    *app.world_mut().resource_mut::<GameTime>() = due_time;
    app.update();

    let world = app.world_mut();
    assert!(world.get_entity(tree).is_err());
    assert!(world.get_entity(pending_entity).is_err());
    assert!(world.get_entity(stump).is_err());
    // Verify no harvestable resource node was spawned at the reclaimed cell.
    assert!(
        world
            .query_filtered::<(&GridPosition, &crate::gameplay::world::HarvestFacets), With<crate::gameplay::world::ResourceNode>>()
            .iter(world)
            .all(|(pos, _)| *pos != tree_position),
        "no harvestable mature tree should be spawned on a reclaimed cell"
    );
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .iter(world)
        .next()
        .expect("world should expose at least one navigation grid");
    assert_eq!(
        navigation.get(tree_position),
        Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
    );
}

#[test]
fn reclaimed_clearings_cancel_pending_timber_regrowth_at_sapling_stage() {
    // Verify that a reclaimed clearing suppresses the Sapling -> Mature transition even
    // when the cell is already occupied at the time the sapling-stage pending fires.
    let mut app = ScheduledAppBuilder::new()
        .without_runtime_invariants()
        .configure_app(|app| {
            app.insert_resource(crate::gameplay::construction::test_construction_catalog());
            app.insert_resource(GameTime::default());
        })
        .with_plugins(crate::gameplay::world::runtime::WorldRuntimePlugin)
        .with_plugins(crate::gameplay::economy::EconomyPlugin)
        .build();

    let tree_position = GridPosition::new(5, 4);
    let (tree, settlement) = {
        let world = app.world_mut();
        world.spawn((WorldMap, NavigationGrid::new(UVec2::new(12, 12), 1)));
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(126), "Trees");
        let settlement = fixture.settlement();
        let tree = fixture.authored_resource_node(tree_position, "timber_tree", 2);
        (tree, settlement)
    };

    let facet = app
        .world_mut()
        .get::<crate::gameplay::world::HarvestFacets>(tree)
        .and_then(|facets| facets.first())
        .expect("timber tree should own a harvest facet");
    app.world_mut()
        .entity_mut(facet)
        .insert(ResourceNodeStock::new(test_id("wood_logs"), 0));

    app.update();

    let stump_due_time = {
        let world = app.world_mut();
        world
            .query::<&PendingWholeNodeRespawn>()
            .single(world)
            .map(|pending| pending.due_time())
            .expect("cleanup should create a pending regrowth record")
    };

    // Advance past the stump stage so the sapling spawns and a new pending for Mature is
    // queued.  No construction site yet so the cell is still walkable at this point.
    *app.world_mut().resource_mut::<GameTime>() = stump_due_time;
    app.update();

    let (sapling_entity, sapling_pending_entity, mature_due_time) = {
        let world = app.world_mut();
        let (e, p) = world
            .query::<(Entity, &PendingWholeNodeRespawn)>()
            .single(world)
            .map(|(e, p)| (e, p.clone()))
            .expect(
                "regrowth should create a pending record targeting Mature after sapling spawns",
            );
        assert_eq!(
            p.respawn_forest_stage(),
            Some(ForestLifecycleStage::Mature),
            "second pending record should target Mature"
        );
        let sapling = p
            .predecessor_stump()
            .expect("sapling pending should reference the sapling entity");
        assert_eq!(
            world.get::<ForestLifecycleStage>(sapling),
            Some(&ForestLifecycleStage::Sapling)
        );
        (sapling, e, p.due_time())
    };

    // Now reclaim the clearing so the mature-tree spawn should be suppressed.
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        let _ = fixture.construction_site("campfire", tree_position);
    }
    {
        let world = app.world_mut();
        world
            .query_filtered::<&mut NavigationGrid, With<WorldMap>>()
            .iter_mut(world)
            .next()
            .expect("world should expose at least one navigation grid")
            .apply_dynamic_cells(
                &[tree_position],
                crate::gameplay::world::DynamicBlocker::ConstructionSite,
            );
    }

    *app.world_mut().resource_mut::<GameTime>() = mature_due_time;
    app.update();

    let world = app.world_mut();
    assert!(world.get_entity(tree).is_err());
    assert!(
        world.get_entity(sapling_pending_entity).is_err(),
        "sapling pending record should be consumed"
    );
    assert!(
        world.get_entity(sapling_entity).is_err(),
        "sapling entity should be despawned when mature transition fires"
    );
    // Verify no harvestable resource node was spawned at the reclaimed cell.
    assert!(
        world
            .query_filtered::<(&GridPosition, &crate::gameplay::world::HarvestFacets), With<crate::gameplay::world::ResourceNode>>()
            .iter(world)
            .all(|(pos, _)| *pos != tree_position),
        "no harvestable mature tree should be spawned on a reclaimed cell"
    );
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .iter(world)
        .next()
        .expect("world should expose at least one navigation grid");
    assert_eq!(
        navigation.get(tree_position),
        Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
    );
}

#[test]
fn stand_recovery_reseeds_new_saplings_after_authored_interval() {
    let mut app = ScheduledAppBuilder::new()
        .without_runtime_invariants()
        .configure_app(|app| {
            app.insert_resource(crate::gameplay::construction::test_construction_catalog());
            app.insert_resource(GameTime::default());
        })
        .with_plugins(crate::gameplay::world::runtime::WorldRuntimePlugin)
        .with_plugins(crate::gameplay::economy::EconomyPlugin)
        .build();

    let seed_position = GridPosition::new(4, 4);
    {
        let world = app.world_mut();
        world.spawn((WorldMap, NavigationGrid::new(UVec2::new(12, 12), 1)));
        world.spawn((
            crate::gameplay::world::TerrainFixture,
            GridRect::new(3, 3, 3, 3),
            test_forest_stand_recovery_profile(100, Box::from([seed_position])),
            ForestStandRecoveryState::new(
                GameTime::default().advance_by_duration(GameTimeDuration::from_hours(84)),
            ),
        ));
    }

    app.update();

    {
        let world = app.world_mut();
        let pending_count = world
            .query::<&PendingWholeNodeRespawn>()
            .iter(world)
            .count();
        assert_eq!(
            pending_count, 0,
            "recovery should wait until the authored reseed interval elapses"
        );
    }

    *app.world_mut().resource_mut::<GameTime>() =
        GameTime::default().advance_by_duration(GameTimeDuration::from_hours(84));
    app.update();

    let world = app.world_mut();
    let sapling = world
        .query_filtered::<(Entity, &GridPosition, &ForestLifecycleStage), With<ResourceNode>>()
        .iter(world)
        .find_map(|(entity, position, stage)| {
            (*position == seed_position && *stage == ForestLifecycleStage::Sapling)
                .then_some(entity)
        })
        .expect("stand recovery should seed a sapling into an eligible clearing");
    let pending = world
        .query::<&PendingWholeNodeRespawn>()
        .single(world)
        .expect("seeded sapling should schedule a mature transition");
    assert_eq!(pending.position(), seed_position);
    assert_eq!(
        pending.due_time(),
        GameTime::default().advance_by_duration(GameTimeDuration::from_hours(168))
    );
    assert_eq!(pending.predecessor_entity(), Some(sapling));
    assert_eq!(
        pending.respawn_forest_stage(),
        Some(ForestLifecycleStage::Mature)
    );
}

#[test]
fn stand_recovery_skips_reclaimed_and_occupied_cells() {
    let mut app = ScheduledAppBuilder::new()
        .without_runtime_invariants()
        .configure_app(|app| {
            app.insert_resource(crate::gameplay::construction::test_construction_catalog());
            app.insert_resource(GameTime::default());
        })
        .with_plugins(crate::gameplay::world::runtime::WorldRuntimePlugin)
        .with_plugins(crate::gameplay::economy::EconomyPlugin)
        .build();

    let blocked_position = GridPosition::new(4, 4);
    let occupied_position = GridPosition::new(5, 4);
    let eligible_position = GridPosition::new(6, 4);
    {
        let world = app.world_mut();
        world.spawn((WorldMap, NavigationGrid::new(UVec2::new(16, 16), 1)));
        world
            .query_filtered::<&mut NavigationGrid, With<WorldMap>>()
            .iter_mut(world)
            .next()
            .expect("world should expose one navigation grid")
            .apply_dynamic_cells(
                &[blocked_position],
                crate::gameplay::world::DynamicBlocker::ConstructionSite,
            );
        world.spawn((ResourceNode, occupied_position));
        world.spawn((
            crate::gameplay::world::TerrainFixture,
            GridRect::new(3, 3, 4, 3),
            test_forest_stand_recovery_profile(
                100,
                Box::from([blocked_position, occupied_position, eligible_position]),
            ),
            ForestStandRecoveryState::new(GameTime::default()),
        ));
    }

    app.update();

    let world = app.world_mut();
    let sapling_positions = world
        .query_filtered::<(&GridPosition, &ForestLifecycleStage), With<ResourceNode>>()
        .iter(world)
        .filter_map(|(position, stage)| {
            (*stage == ForestLifecycleStage::Sapling).then_some(*position)
        })
        .collect::<Vec<_>>();
    assert_eq!(sapling_positions, vec![eligible_position]);
    assert_eq!(
        world
            .query::<&PendingWholeNodeRespawn>()
            .single(world)
            .expect("seeded sapling should schedule a mature transition")
            .position(),
        eligible_position
    );
}

#[test]
fn stand_recovery_shortens_retry_interval_when_far_below_target_density() {
    let mut app = ScheduledAppBuilder::new()
        .without_runtime_invariants()
        .configure_app(|app| {
            app.insert_resource(crate::gameplay::construction::test_construction_catalog());
            app.insert_resource(GameTime::default());
        })
        .with_plugins(crate::gameplay::world::runtime::WorldRuntimePlugin)
        .with_plugins(crate::gameplay::economy::EconomyPlugin)
        .build();

    {
        let world = app.world_mut();
        world.spawn((WorldMap, NavigationGrid::new(UVec2::new(10, 10), 1)));
        world.spawn((
            crate::gameplay::world::TerrainFixture,
            GridRect::new(3, 3, 2, 2),
            test_forest_stand_recovery_profile(
                75,
                Box::from([
                    GridPosition::new(3, 3),
                    GridPosition::new(4, 3),
                    GridPosition::new(3, 4),
                    GridPosition::new(4, 4),
                ]),
            ),
            ForestStandRecoveryState::new(GameTime::default()),
        ));
    }

    app.update();

    let world = app.world_mut();
    let next_attempt_time = world
        .query::<&ForestStandRecoveryState>()
        .single(world)
        .expect("stand recovery state should remain attached")
        .next_attempt_time();
    assert_eq!(
        next_attempt_time,
        GameTime::default().advance_by_duration(GameTimeDuration::from_hours(42))
    );
}

#[test]
fn wildlife_pressure_delays_pending_sapling_promotion() {
    let mut harness = ScheduledAppBuilder::new()
        .without_runtime_invariants()
        .configure_app(|app| {
            app.insert_resource(crate::gameplay::construction::test_construction_catalog());
        })
        .with_plugins(crate::gameplay::world::runtime::WorldRuntimePlugin)
        .with_plugins(crate::gameplay::economy::EconomyPlugin)
        .build_gameplay_loop_harness();

    let original_due_time =
        GameTime::default().advance_by_duration(GameTimeDuration::from_hours(84));
    harness.world_mut().spawn(PendingWholeNodeRespawn::new(
        GridPosition::new(3, 3),
        crate::gameplay::catalog::vanilla_ids::node_kinds::TIMBER_TREE,
        original_due_time,
        crate::gameplay::world::WholeNodeRespawnTemplate::new(
            crate::gameplay::economy::WholeNodeRespawnPolicy::new(GameTimeDuration::from_hours(
                168,
            )),
            [crate::gameplay::world::HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("wood_logs"), 2),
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
        ),
        None,
        Some(ForestLifecycleStage::Mature),
    ));
    let _ = spawn_test_wildlife(harness.world_mut(), GridRect::new(3, 3, 1, 1));

    harness.run_fixed_step(TestAppBuilder::TEST_FIXED_TIMESTEP);

    let delayed_due_time = {
        let world = harness.world_mut();
        world
            .query::<&PendingWholeNodeRespawn>()
            .single(world)
            .expect("sapling promotion should remain pending")
            .due_time()
    };
    assert!(
        delayed_due_time > original_due_time,
        "overlapping wildlife should push sapling promotion farther into the future"
    );
}

#[test]
fn wildlife_pressure_slows_stand_reseed_scheduling() {
    let mut app = ScheduledAppBuilder::new()
        .without_runtime_invariants()
        .configure_app(|app| {
            app.insert_resource(crate::gameplay::construction::test_construction_catalog());
            app.insert_resource(GameTime::default());
        })
        .with_plugins(crate::gameplay::world::runtime::WorldRuntimePlugin)
        .with_plugins(crate::gameplay::economy::EconomyPlugin)
        .build();

    {
        let world = app.world_mut();
        world.spawn((WorldMap, NavigationGrid::new(UVec2::new(10, 10), 1)));
        world.spawn((
            crate::gameplay::world::TerrainFixture,
            GridRect::new(3, 3, 2, 2),
            test_forest_stand_recovery_profile(
                75,
                Box::from([
                    GridPosition::new(3, 3),
                    GridPosition::new(4, 3),
                    GridPosition::new(3, 4),
                    GridPosition::new(4, 4),
                ]),
            ),
            ForestStandRecoveryState::new(GameTime::default()),
        ));
        let _ = spawn_test_wildlife(world, GridRect::new(3, 3, 2, 2));
    }

    app.update();

    let world = app.world_mut();
    let next_attempt_time = world
        .query::<&ForestStandRecoveryState>()
        .single(world)
        .expect("stand recovery state should remain attached")
        .next_attempt_time();
    assert_eq!(
        next_attempt_time,
        GameTime::default().advance_by_duration(GameTimeDuration::from_hours_f32(52.5))
    );
}

#[test]
fn stand_recovery_stops_once_authored_density_target_is_met() {
    let mut app = ScheduledAppBuilder::new()
        .without_runtime_invariants()
        .configure_app(|app| {
            app.insert_resource(crate::gameplay::construction::test_construction_catalog());
            app.insert_resource(GameTime::default());
        })
        .with_plugins(crate::gameplay::world::runtime::WorldRuntimePlugin)
        .with_plugins(crate::gameplay::economy::EconomyPlugin)
        .build();

    {
        let world = app.world_mut();
        world.spawn((WorldMap, NavigationGrid::new(UVec2::new(10, 10), 1)));
        world.spawn((
            crate::gameplay::world::TerrainFixture,
            GridRect::new(3, 3, 2, 2),
            test_forest_stand_recovery_profile(
                50,
                Box::from([
                    GridPosition::new(3, 3),
                    GridPosition::new(4, 3),
                    GridPosition::new(3, 4),
                    GridPosition::new(4, 4),
                ]),
            ),
            ForestStandRecoveryState::new(GameTime::default()),
        ));
    }

    app.update();
    *app.world_mut().resource_mut::<GameTime>() =
        GameTime::default().advance_by_duration(GameTimeDuration::from_hours(84));
    app.update();
    *app.world_mut().resource_mut::<GameTime>() =
        GameTime::default().advance_by_duration(GameTimeDuration::from_hours(168));
    app.update();

    let world = app.world_mut();
    let active_positions = world
        .query_filtered::<(&GridPosition, &crate::gameplay::economy::ResourceNodeKind), With<ResourceNode>>()
        .iter(world)
        .filter_map(|(position, kind)| {
            (*kind == crate::gameplay::catalog::vanilla_ids::node_kinds::TIMBER_TREE)
                .then_some(*position)
        })
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(
        active_positions.len(),
        2,
        "stand recovery should stop reseeding once the authored target count is reached"
    );
    assert_eq!(
        world
            .query::<&PendingWholeNodeRespawn>()
            .iter(world)
            .count(),
        0,
        "no additional reseed should remain queued once the target density is met"
    );
}

#[test]
fn promoting_sites_to_buildings_updates_blocker_kind_incrementally() {
    let (mut app, settlement) = navigation_sync_test_app();
    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(crate::gameplay::world::tests::support::building_content_id(
                "hut",
            )),
            GridPosition::new(9, 3),
        ))
        .id();

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    {
        let world = app.world_mut();
        let navigation = world
            .query_filtered::<&NavigationGrid, With<WorldMap>>()
            .single(world)
            .unwrap();
        assert_eq!(
            navigation.get(GridPosition::new(9, 3)),
            Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
        );
    }

    app.world_mut()
        .entity_mut(site)
        .remove::<(ConstructionSite, ConstructionTarget)>()
        .insert(Building::from(
            crate::gameplay::world::tests::support::building_kind("hut"),
        ));
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();
    assert_eq!(
        navigation.get(GridPosition::new(9, 3)),
        Some(TerrainCell::Blocked(NavigationBlocker::Building))
    );
}

#[test]
fn removing_overlapping_buildings_preserves_construction_site_blockers() {
    let (mut app, settlement) = navigation_sync_test_app();
    let building = app
        .world_mut()
        .spawn((
            BuildingBundle::new(
                settlement,
                crate::gameplay::world::tests::support::building_kind("storage_hut"),
            ),
            GridPosition::new(4, 4),
            Inventory::default(),
            authored_storage_access(storage_access_role_ids::PUBLIC_STORAGE),
        ))
        .id();
    app.world_mut().spawn((
        ConstructionSiteBundle::new(settlement),
        ConstructionTarget(crate::gameplay::world::tests::support::building_content_id(
            "storage_hut",
        )),
        GridPosition::new(4, 4),
    ));

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    {
        let world = app.world_mut();
        let navigation = world
            .query_filtered::<&NavigationGrid, With<WorldMap>>()
            .single(world)
            .unwrap();
        assert_eq!(
            navigation.get(GridPosition::new(4, 4)),
            Some(TerrainCell::Blocked(NavigationBlocker::Building))
        );
    }

    app.world_mut().despawn(building);
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();
    assert_eq!(
        navigation.get(GridPosition::new(4, 4)),
        Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
    );
}
