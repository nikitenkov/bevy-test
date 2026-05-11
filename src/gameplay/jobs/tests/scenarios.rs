use super::*;
use crate::gameplay::construction::workstation::WorkstationBufferEntities;
use crate::gameplay::economy::{ResourceCatalog, ResourceNodeStock, StorageAccess};
use crate::gameplay::settlement::{
    BelongsToSettlement, Building, ConstructionSite, SettlementBuildQueue,
    SettlementResourceTargets, SettlementUnlockState,
};
use crate::gameplay::testing::scenarios::perturbation::{
    PerturbationNavigationBlocker, ScenarioPerturbationHarness,
    find_walkable_anchor_with_open_neighbors, nearby_walkable_empty_cells, orthogonal_neighbors,
};
use crate::gameplay::world::{HarvestFacets, ResourceNode};

fn harvest_jobs_for_sources(
    world: &mut World,
    settlement: Entity,
    sources: &HashSet<Entity>,
) -> Vec<TestingJobSnapshot> {
    collect_settlement_job_snapshots(world, settlement)
        .into_iter()
        .filter(|job| {
            job.kind == JobKind::Harvest
                && matches!(job.source, JobEndpoint::Entity(source) if sources.contains(&source))
        })
        .collect()
}

fn authored_resource_id(world: &World, key: &str) -> ResourceId {
    world
        .resource::<ResourceCatalog>()
        .resolve(key)
        .unwrap_or_else(|error| panic!("scenario test should resolve resource `{key}`: {error}"))
}

fn settlement_owned_inventory_amount(
    world: &mut World,
    settlement: Entity,
    resource: ResourceId,
) -> u32 {
    world
        .query::<(&BelongsToSettlement, &Inventory)>()
        .iter(world)
        .filter_map(|(belongs_to, inventory)| {
            (belongs_to.settlement() == settlement).then_some(inventory.amount(resource))
        })
        .sum()
}

#[test]
fn harvest_jobs_reopen_for_twelve_sources_across_blockers_and_node_churn() {
    const NODE_COUNT: usize = 12;

    let sticks = test_id("sticks");
    let mut settlement = Entity::PLACEHOLDER;
    let mut harvest_nodes = Vec::new();
    let mut harvest_facets = Vec::new();
    let mut blocked_cells = HashSet::new();

    let mut harness = ScenarioPerturbationHarness::sandbox().with_setup(|app, player| {
        settlement = player;
        let world = app.world_mut();
        let anchor = find_walkable_anchor_with_open_neighbors(world);
        let positions = nearby_walkable_empty_cells(world, anchor);
        assert!(
            positions.len() >= NODE_COUNT,
            "expected enough open cells for the harvest-jobs scenario"
        );

        let existing_sites = world
            .query_filtered::<(Entity, &BelongsToSettlement), With<ConstructionSite>>()
            .iter(world)
            .filter_map(|(entity, belongs_to)| {
                (belongs_to.settlement() == settlement).then_some(entity)
            })
            .collect::<Vec<_>>();
        for site in existing_sites {
            let _ = world.despawn(site);
        }

        let existing_stick_nodes = world
            .query_filtered::<Entity, With<ResourceNode>>()
            .iter(world)
            .filter(|node| {
                world.get::<HarvestFacets>(*node).is_some_and(|facets| {
                    facets.iter().any(|facet| {
                        world
                            .get::<ResourceNodeStock>(facet)
                            .is_some_and(|stock| stock.resource() == sticks)
                    })
                })
            })
            .collect::<Vec<_>>();
        for node in existing_stick_nodes {
            let _ = world.despawn(node);
        }

        world
            .entity_mut(settlement)
            .insert(SettlementBuildQueue::default());
        world
            .entity_mut(settlement)
            .remove::<crate::gameplay::world::bootstrap::ScenarioProgressionState>();

        if let Some(mut targets) = world.get_mut::<SettlementResourceTargets>(settlement) {
            *targets = SettlementResourceTargets::dormant_outpost(&test_resource_catalog());
            targets.set(sticks, (NODE_COUNT * 8) as u32);
            targets.set_reserve_days(0);
        }

        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        for position in positions.into_iter().take(NODE_COUNT) {
            harvest_nodes.push(fixture.resource_node(
                position,
                node_kinds::STICK_SCRUB,
                crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
                ResourceNodeStock::new(sticks, 8),
            ));
            blocked_cells.extend(orthogonal_neighbors(position));
        }
        drop(fixture);

        for node in &harvest_nodes {
            let facet = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| resolver.harvest_source_primary_facet_entity(*node),
            )
            .expect("scenario harvest nodes should expose primary facets");
            harvest_facets.push(facet);
        }

        crate::gameplay::economy::test_support::force_dirty_settlement_storage_summaries(
            world,
            vec![settlement],
        );
        crate::gameplay::world::testing::exploration::reveal_entire_world_for_tests(world);
    });

    let facet_set = harvest_facets.iter().copied().collect::<HashSet<_>>();
    let blocked_cells = blocked_cells.into_iter().collect::<Vec<_>>();

    let mut scenario_jobs = Vec::new();
    for _ in 0..6 {
        harness.advance_seconds(1);
        scenario_jobs = harvest_jobs_for_sources(harness.world_mut(), settlement, &facet_set);
        if scenario_jobs.len() >= 10 {
            break;
        }
    }
    assert!(scenario_jobs.len() >= 10, "{scenario_jobs:?}");
    let initial_job_count = scenario_jobs.len();

    harness
        .queue_navigation_cells(
            PerturbationNavigationBlocker::Building,
            true,
            blocked_cells.iter().copied(),
        )
        .advance_seconds(1);

    let mut blocked_jobs = Vec::new();
    for _ in 0..6 {
        blocked_jobs = harvest_jobs_for_sources(harness.world_mut(), settlement, &facet_set)
            .into_iter()
            .filter(|job| !job.lifecycle.is_terminal())
            .collect::<Vec<_>>();
        if blocked_jobs.is_empty() {
            break;
        }
        harness.advance_seconds(1);
    }
    assert!(blocked_jobs.len() <= initial_job_count, "{blocked_jobs:?}");
    assert!(
        blocked_jobs
            .iter()
            .all(|job| matches!(job.lifecycle, JobLifecycle::Blocked | JobLifecycle::Claimed)),
        "{blocked_jobs:?}"
    );
    assert!(
        blocked_jobs
            .iter()
            .any(|job| job.lifecycle == JobLifecycle::Blocked),
        "{blocked_jobs:?}"
    );

    harness
        .queue_navigation_cells(
            PerturbationNavigationBlocker::Building,
            false,
            blocked_cells.iter().copied(),
        )
        .advance_seconds(1);

    let mut reopened_jobs = Vec::new();
    for _ in 0..6 {
        reopened_jobs = harvest_jobs_for_sources(harness.world_mut(), settlement, &facet_set);
        if reopened_jobs.len() >= 10 {
            break;
        }
        harness.advance_seconds(1);
    }
    assert!(reopened_jobs.len() >= 10, "{reopened_jobs:?}");

    let removed_facets = harvest_facets[0..4].iter().copied().collect::<HashSet<_>>();
    for node in &harvest_nodes[0..4] {
        harness.queue_despawn(*node);
    }
    harness.advance_seconds(1);

    let mut churned_jobs = Vec::new();
    for _ in 0..20 {
        churned_jobs = harvest_jobs_for_sources(harness.world_mut(), settlement, &removed_facets)
            .into_iter()
            .filter(|job| !job.lifecycle.is_terminal())
            .collect::<Vec<_>>();
        if churned_jobs.is_empty() {
            break;
        }
        harness.advance_seconds(1);
    }
    assert!(churned_jobs.is_empty(), "{churned_jobs:?}");

    let surviving_facets = harvest_facets[4..].iter().copied().collect::<HashSet<_>>();
    let surviving_jobs =
        harvest_jobs_for_sources(harness.world_mut(), settlement, &surviving_facets);
    assert!(!surviving_jobs.is_empty(), "{surviving_jobs:?}");
}

#[test]
fn sandbox_crafters_hut_full_sticks_recovery_routes_stone_to_workbench_and_crafts_stone_axe() {
    let mut settlement = Entity::PLACEHOLDER;
    let mut crafters_hut = Entity::PLACEHOLDER;
    let mut workbench = Entity::PLACEHOLDER;

    let mut harness = ScenarioPerturbationHarness::sandbox().with_setup(|app, player| {
        settlement = player;
        crate::gameplay::testing::runtime::run_update_step(app);

        let world = app.world_mut();
        let sticks = authored_resource_id(world, "sticks");
        let stone = authored_resource_id(world, "stone");
        let stone_axe = authored_resource_id(world, "stone_axe");

        world
            .entity_mut(settlement)
            .insert(SettlementBuildQueue::default())
            .remove::<crate::gameplay::world::bootstrap::ScenarioProgressionState>();

        let existing_sites = world
            .query_filtered::<(Entity, &BelongsToSettlement), With<ConstructionSite>>()
            .iter(world)
            .filter_map(|(entity, belongs_to)| {
                (belongs_to.settlement() == settlement).then_some(entity)
            })
            .collect::<Vec<_>>();
        for site in existing_sites {
            let _ = world.despawn(site);
        }

        apply_unlock(
            &mut world.get_mut::<SettlementUnlockState>(settlement).unwrap(),
            STORAGE,
        );
        apply_unlock(
            &mut world.get_mut::<SettlementUnlockState>(settlement).unwrap(),
            PRIMITIVE_CRAFTING,
        );

        {
            let mut targets = world
                .get_mut::<SettlementResourceTargets>(settlement)
                .expect("sandbox should expose resource targets");
            let resources = targets
                .iter()
                .map(|(resource, _)| resource)
                .collect::<Vec<_>>();
            for resource in resources {
                targets.set(resource, 0);
            }
            targets.set_reserve_days(0);
            targets.set_birth_reserve_days(0);
            targets.set(stone_axe, 1);
        }

        crafters_hut = world
            .query_filtered::<(Entity, &BelongsToSettlement, &Building), With<Building>>()
            .iter(world)
            .find_map(|(entity, belongs_to, building)| {
                (belongs_to.settlement() == settlement
                    && *building.content_id()
                        == crate::gameplay::construction::prelude::BuildingContentId::from(
                            "crafters_hut",
                        ))
                .then_some(entity)
            })
            .expect("sandbox should include the authored crafter's hut");

        let buffer_entities = world
            .get::<WorkstationBufferEntities>(crafters_hut)
            .copied()
            .expect("sandbox crafter's hut should materialize workstation buffers");
        workbench = world
            .entity(crafters_hut)
            .get::<crate::gameplay::construction::workstation::WorkstationWorkbenchEntities>()
            .and_then(|workbenches| workbenches.iter().next())
            .expect("sandbox crafter's hut should expose one workbench");

        let input_capacity = world
            .get::<crate::gameplay::construction::components::WorkstationCapacity>(crafters_hut)
            .expect("sandbox crafter's hut should expose workstation capacity")
            .input_buffer_capacity;
        {
            let mut input_inventory = world.get_mut::<Inventory>(buffer_entities.input()).unwrap();
            let existing_sticks = input_inventory.amount(sticks);
            if existing_sticks > 0 {
                let _ = input_inventory.remove(sticks, existing_sticks);
            }
            input_inventory.add_stable(sticks, input_capacity);
        }

        crate::gameplay::world::testing::exploration::reveal_entire_world_for_tests(world);

        let storages = world
            .query::<(Entity, &BelongsToSettlement, &StorageAccess)>()
            .iter(world)
            .filter_map(|(entity, belongs_to, access)| {
                (belongs_to.settlement() == settlement && *access == StorageAccess::Public)
                    .then_some(entity)
            })
            .collect::<Vec<_>>();
        let storage = *storages
            .first()
            .expect("sandbox should expose public storage");
        for entity in storages {
            let mut inventory = world.get_mut::<Inventory>(entity).unwrap();
            for resource in [sticks, stone, stone_axe] {
                let amount = inventory.amount(resource);
                if amount > 0 {
                    let _ = inventory.remove(resource, amount);
                }
            }
        }
        world
            .get_mut::<Inventory>(storage)
            .unwrap()
            .add_stable(stone, 1);

        crate::gameplay::economy::mark_dirty_settlement_storage_summaries(world, [settlement]);
        crate::gameplay::settlement::mark_jobs_planning_inputs_dirty_entities(
            world,
            [
                settlement,
                storage,
                crafters_hut,
                buffer_entities.input(),
                workbench,
            ],
        );
    });

    let stone = authored_resource_id(harness.world_mut(), "stone");
    let stone_axe = authored_resource_id(harness.world_mut(), "stone_axe");
    let mut saw_workbench_stone_delivery = false;
    let mut saw_stone_axe_execution = false;
    let mut latest_jobs = Vec::new();

    for _ in 0..120 {
        harness.advance_seconds(1);
        let jobs = collect_settlement_job_snapshots(harness.world_mut(), settlement);
        latest_jobs = jobs.clone();
        saw_workbench_stone_delivery |= jobs.iter().any(|job| {
            job.kind == JobKind::HaulToWorkstationInput
                && job.destination == JobEndpoint::Entity(workbench)
                && job.recipe == Some(JobRecipe(crate::gameplay::crafting::CRAFT_STONE_AXE))
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: stone,
                        amount: 1,
                    })
        });
        saw_stone_axe_execution |= jobs.iter().any(|job| {
            job.kind == JobKind::RecipeExecution
                && job.recipe == Some(JobRecipe(crate::gameplay::crafting::CRAFT_STONE_AXE))
        });

        if settlement_owned_inventory_amount(harness.world_mut(), settlement, stone_axe) > 0 {
            break;
        }
    }

    assert!(
        saw_workbench_stone_delivery,
        "expected stone haul to the crafter's hut workbench, got {latest_jobs:?}"
    );
    assert!(
        saw_stone_axe_execution,
        "expected stone-axe recipe execution during the recovery scenario, got {latest_jobs:?}"
    );
    assert_eq!(
        settlement_owned_inventory_amount(harness.world_mut(), settlement, stone_axe),
        1
    );
    assert!(
        harness
            .world_mut()
            .get::<WorkstationBufferEntities>(crafters_hut)
            .is_some(),
        "scenario should preserve crafter's hut workstation storage"
    );
}
