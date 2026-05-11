use super::support::*;
use crate::gameplay::construction::components::ShelterCapacity;
use crate::gameplay::economy::{ReservesTarget, ResourceReservation};
use crate::gameplay::settlement::{ConstructionSite, ResidentHouseholds, SettlementBuildQueue};
use crate::gameplay::testing::capture::{
    capture_entity_resource_amount, collect_settlement_job_snapshots,
};
use crate::gameplay::testing::fixtures::SettlementFixtureBuilder;
use crate::gameplay::testing::inspectors::{TestingJobSnapshot, collect_worker_snapshots};
use crate::gameplay::testing::runtime::bootstrapped_gameplay_app_with_authored_start;
use crate::gameplay::testing::scenarios::perturbation::{
    PerturbationNavigationBlocker, ScenarioPerturbationHarness,
    find_walkable_anchor_with_open_neighbors, nearby_walkable_empty_cells, orthogonal_neighbors,
};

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

fn total_inventory_amount(world: &World, entities: &[Entity], resource: ResourceId) -> u32 {
    entities
        .iter()
        .map(|entity| {
            world
                .get::<Inventory>(*entity)
                .map_or(0, |inventory| inventory.amount(resource))
        })
        .sum()
}

fn total_node_stock(world: &World, nodes: &[Entity], resource: ResourceId) -> u32 {
    nodes
        .iter()
        .map(|entity| {
            world
                .get::<ResourceNodeStock>(*entity)
                .filter(|stock| stock.resource() == resource)
                .map_or(0, |stock| stock.remaining())
        })
        .sum()
}

fn reservations_targeting(world: &mut World, targets: &HashSet<Entity>) -> Vec<Entity> {
    world
        .query_filtered::<(Entity, &ReservesTarget), With<ResourceReservation>>()
        .iter(world)
        .filter_map(|(reservation, target)| {
            targets.contains(&target.target()).then_some(reservation)
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RestScenarioShelterMode {
    InPlace,
    ResidencePreferred,
}

#[derive(Debug, Clone, Copy)]
struct RestScenarioEntities {
    citizen: Entity,
    storage: Entity,
    home: Option<Entity>,
    nearby_shelter: Option<Entity>,
    start: GridPosition,
}

#[derive(Debug, Default)]
struct RestScenarioObservation {
    rest_seconds: u32,
    first_work_rest_exhaustion: Option<f32>,
    first_work_second: Option<u32>,
    stored_sticks: u32,
    rested_inside_home: bool,
    rested_inside_nearby_shelter: bool,
    rested_inside_any_building: bool,
    rest_positions: HashSet<GridPosition>,
    final_rest_exhaustion: f32,
    final_intention: Option<CurrentIntention>,
}

fn clear_rest_scenario_entities(world: &mut World, settlement: Entity) {
    let settlement_entities = world
        .query::<(Entity, &BelongsToSettlement)>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| {
            (belongs_to.settlement() == settlement && entity != settlement).then_some(entity)
        })
        .collect::<Vec<_>>();
    for entity in settlement_entities {
        let _ = world.despawn(entity);
    }

    let existing_nodes = world
        .query_filtered::<Entity, With<ResourceNode>>()
        .iter(world)
        .collect::<Vec<_>>();
    for node in existing_nodes {
        let _ = world.despawn(node);
    }

    world
        .entity_mut(settlement)
        .insert(SettlementBuildQueue::default())
        .remove::<crate::gameplay::world::bootstrap::ScenarioProgressionState>();
}

fn configure_rest_cycle_scenario(
    world: &mut World,
    settlement: Entity,
    shelter_mode: RestScenarioShelterMode,
    initial_rest_exhaustion: f32,
) -> RestScenarioEntities {
    clear_rest_scenario_entities(world, settlement);

    let sticks = test_id("sticks");
    let anchor = find_walkable_anchor_with_open_neighbors(world);
    let positions = nearby_walkable_empty_cells(world, anchor);
    assert!(
        positions.len() >= 6,
        "expected enough open cells for the rest scenario fixture"
    );

    let start = positions[0];
    let storage_position = positions[1];
    let node_position = positions[2];
    let nearby_shelter_position = positions[3];
    let home_position = positions[4];

    let (citizen, storage) = {
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        let storage = fixture.public_storage(storage_position, 64);
        let citizen = fixture.citizen("Sleepy Worker", start);
        fixture.resource_node(
            node_position,
            node_kinds::STICK_SCRUB,
            crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            ResourceNodeStock::new(sticks, 6),
        );
        (citizen, storage)
    };

    let (home, nearby_shelter) = match shelter_mode {
        RestScenarioShelterMode::InPlace => (None, None),
        RestScenarioShelterMode::ResidencePreferred => {
            let nearby_shelter = world
                .spawn((
                    BuildingBundle::new(settlement, building_kind("hut")),
                    nearby_shelter_position,
                    Enterable,
                    ShelterCapacity {
                        occupant_capacity: 4,
                        household_capacity: 1,
                    },
                    ResidentHouseholds::default(),
                ))
                .id();
            let home = world
                .spawn((
                    BuildingBundle::new(settlement, building_kind("hut")),
                    home_position,
                    Enterable,
                    ShelterCapacity {
                        occupant_capacity: 4,
                        household_capacity: 1,
                    },
                    ResidentHouseholds::default(),
                ))
                .id();
            let household = world.spawn(HouseholdBundle::new(settlement)).id();
            world.entity_mut(household).insert(HouseholdResidence(home));
            world
                .entity_mut(citizen)
                .insert(BelongsToHousehold(household));
            (Some(home), Some(nearby_shelter))
        }
    };

    world.entity_mut(citizen).insert(CitizenCapabilities {
        can_claim_jobs: true,
        can_haul_resources: true,
        can_build: false,
        can_execute_recipes: false,
    });
    let mut needs = world
        .get_mut::<Needs>(citizen)
        .expect("scenario citizen should expose Needs");
    needs.get_mut(need_ids::REST).current = initial_rest_exhaustion;
    needs.get_mut(need_ids::REST).max = 100.0;
    needs.get_mut(need_ids::REST).critical_threshold = 80.0;
    needs.get_mut(need_ids::HUNGER).current = 0.0;
    needs.get_mut(need_ids::HUNGER).max = 1_000.0;
    needs.get_mut(need_ids::HUNGER).critical_threshold = 800.0;
    needs.get_mut(need_ids::THIRST).current = 0.0;
    needs.get_mut(need_ids::THIRST).max = 1_000.0;
    needs.get_mut(need_ids::THIRST).critical_threshold = 800.0;
    drop(needs);

    let mut targets =
        SettlementResourceTargets::dormant_outpost(&crate::prelude::test_resource_catalog());
    targets.set(sticks, 6);
    targets.set_reserve_days(0);
    world.entity_mut(settlement).insert(targets);

    crate::gameplay::economy::test_support::force_dirty_settlement_storage_summaries(
        world,
        vec![settlement],
    );
    crate::gameplay::settlement::mark_jobs_planning_inputs_dirty_entities(
        world,
        [settlement, citizen, storage].into_iter(),
    );

    RestScenarioEntities {
        citizen,
        storage,
        home,
        nearby_shelter,
        start,
    }
}

fn observe_rest_cycle_scenario(
    app: &mut App,
    entities: RestScenarioEntities,
    max_seconds: u32,
) -> RestScenarioObservation {
    let sticks = test_id("sticks");
    let mut observation = RestScenarioObservation::default();

    for second in 1..=max_seconds {
        run_gameplay_loop_steps(app, 1, Duration::from_secs(1));
        let world = app.world();
        let needs = world
            .get::<Needs>(entities.citizen)
            .expect("scenario citizen should still exist");
        let rest_exhaustion = needs.get(need_ids::REST).current;
        let intention = world.get::<CurrentIntention>(entities.citizen).copied();
        let current_activity = world
            .get::<CurrentActivityPlan>(entities.citizen)
            .and_then(CurrentActivityPlan::current);
        let inside = world.get::<InsideBuilding>(entities.citizen).copied();
        let position = world
            .get::<GridPosition>(entities.citizen)
            .copied()
            .expect("scenario citizen should expose a position");
        let is_resting = current_activity.is_some_and(|activity| activity.is_timed::<RestWork>());
        observation.final_rest_exhaustion = rest_exhaustion;
        observation.final_intention = intention;

        if is_resting {
            observation.rest_seconds += 1;
            observation.rest_positions.insert(position);
            if let Some(inside) = inside {
                observation.rested_inside_any_building = true;
                if Some(inside.0) == entities.home {
                    observation.rested_inside_home = true;
                }
                if Some(inside.0) == entities.nearby_shelter {
                    observation.rested_inside_nearby_shelter = true;
                }
            }
        }

        if observation.first_work_second.is_none()
            && matches!(intention, Some(CurrentIntention::ExecuteSettlementJob(_)))
        {
            observation.first_work_second = Some(second);
            observation.first_work_rest_exhaustion = Some(rest_exhaustion);
        }

        observation.stored_sticks =
            capture_entity_resource_amount(world, entities.storage, sticks).unwrap_or(0);
        if observation.first_work_second.is_some() && observation.stored_sticks > 0 {
            break;
        }
    }

    observation
}

#[test]
fn harvesters_recover_after_storage_blockers_and_repeated_target_churn() {
    const WORKER_COUNT: usize = 12;

    let sticks = test_id("sticks");
    let mut settlement = Entity::PLACEHOLDER;
    let mut storage = Entity::PLACEHOLDER;
    let mut workers = Vec::new();
    let mut harvest_nodes = Vec::new();
    let mut harvest_facets = Vec::new();
    let mut blocker_cells = Vec::new();

    let mut harness = ScenarioPerturbationHarness::sandbox().with_setup(|app, player| {
        settlement = player;
        let world = app.world_mut();
        let storage_position = find_walkable_anchor_with_open_neighbors(world);
        blocker_cells = orthogonal_neighbors(storage_position).to_vec();
        let positions = nearby_walkable_empty_cells(world, storage_position)
            .into_iter()
            .filter(|position| !blocker_cells.contains(position))
            .collect::<Vec<_>>();
        assert!(
            positions.len() >= WORKER_COUNT * 2,
            "expected enough open cells for the long-run harvest scenario"
        );

        let existing_public_storages = world
            .query_filtered::<(Entity, &BelongsToSettlement, &StorageAccess), With<Inventory>>()
            .iter(world)
            .filter_map(|(entity, belongs_to, access)| {
                (belongs_to.settlement() == settlement && *access == StorageAccess::Public)
                    .then_some(entity)
            })
            .collect::<Vec<_>>();
        for existing_storage in existing_public_storages {
            world
                .entity_mut(existing_storage)
                .insert(StorageAccess::Restricted);
        }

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

        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        storage = fixture.public_storage(storage_position, 128);
        for index in 0..WORKER_COUNT {
            workers.push(fixture.citizen(&format!("Scenario Harvester {index}"), positions[index]));
        }

        let nodes = (0..WORKER_COUNT)
            .map(|index| {
                fixture.resource_node(
                    positions[WORKER_COUNT + index],
                    node_kinds::STICK_SCRUB,
                    crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
                    ResourceNodeStock::new(sticks, 8),
                )
            })
            .collect::<Vec<_>>();
        harvest_nodes.extend(nodes.iter().copied());
        drop(fixture);

        for worker in &workers {
            world.entity_mut(*worker).insert(CitizenCapabilities {
                can_claim_jobs: true,
                can_haul_resources: true,
                can_build: false,
                can_execute_recipes: false,
            });
        }

        let mut targets =
            SettlementResourceTargets::dormant_outpost(&crate::prelude::test_resource_catalog());
        targets.set(sticks, (WORKER_COUNT * 8) as u32);
        targets.set_reserve_days(0);
        world.entity_mut(settlement).insert(targets);

        for node in nodes {
            let facet = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| resolver.harvest_source_primary_facet_entity(node),
            )
            .expect("harvest scenario nodes should expose primary facets");
            harvest_facets.push(facet);
        }

        crate::gameplay::economy::test_support::force_dirty_settlement_storage_summaries(
            world,
            vec![settlement],
        );
    });

    let worker_set = workers.iter().copied().collect::<HashSet<_>>();
    let facet_set = harvest_facets.iter().copied().collect::<HashSet<_>>();

    let mut scenario_jobs = Vec::new();
    for _ in 0..6 {
        harness.advance_seconds(1);
        scenario_jobs = harvest_jobs_for_sources(harness.world_mut(), settlement, &facet_set);
        let initial_storage_amount =
            capture_entity_resource_amount(harness.world(), storage, sticks).unwrap_or(0);
        if scenario_jobs.len() >= 10 && initial_storage_amount > 0 {
            break;
        }
    }
    let construction_catalog = harness
        .world()
        .resource::<crate::gameplay::construction::prelude::ConstructionCatalog>(
    );
    let planning_snapshot = harness
        .world()
        .resource::<crate::gameplay::jobs::JobsPlanningSnapshot>()
        .for_settlement(construction_catalog, settlement)
        .map(|plan| {
            format!(
                "workers={} public_storage={} sticks_target={:?} public_amounts={:?}",
                plan.living_workers,
                plan.has_public_storage,
                plan.resource_targets.get(sticks),
                plan.public_amounts
            )
        });
    let settlement_jobs = collect_settlement_job_snapshots(harness.world_mut(), settlement);
    assert!(
        scenario_jobs.len() >= 10,
        "{scenario_jobs:?} {planning_snapshot:?} {settlement_jobs:?}"
    );
    let initial_storage_amount =
        capture_entity_resource_amount(harness.world(), storage, sticks).unwrap_or(0);
    assert!(
        initial_storage_amount > 0,
        "{scenario_jobs:?} {settlement_jobs:?}"
    );

    let mut saw_blocked_delivery_pressure = false;
    for _ in 0..8 {
        harness
            .queue_navigation_cells(
                PerturbationNavigationBlocker::Building,
                true,
                blocker_cells.iter().copied(),
            )
            .advance_seconds(1);
        if total_inventory_amount(harness.world(), &workers, sticks) > 0 {
            saw_blocked_delivery_pressure = true;
            break;
        }
    }
    assert!(saw_blocked_delivery_pressure, "{scenario_jobs:?}");

    let first_wave = harvest_facets[0..4].iter().copied().collect::<HashSet<_>>();
    for node in &harvest_nodes[0..4] {
        harness.queue_despawn(*node);
    }
    harness.advance_seconds(1);
    let mut first_wave_reservations = reservations_targeting(harness.world_mut(), &first_wave);
    for _ in 0..4 {
        if first_wave_reservations.is_empty() {
            break;
        }
        harness.advance_seconds(1);
        first_wave_reservations = reservations_targeting(harness.world_mut(), &first_wave);
    }
    assert!(
        first_wave_reservations.is_empty(),
        "first target-despawn wave should clear reservations for removed facets"
    );

    let second_wave = harvest_facets[4..8].iter().copied().collect::<HashSet<_>>();
    for node in &harvest_nodes[4..8] {
        harness.queue_despawn(*node);
    }
    harness
        .queue_navigation_cells(
            PerturbationNavigationBlocker::Building,
            false,
            blocker_cells.iter().copied(),
        )
        .advance_seconds(1);
    let mut second_wave_reservations = reservations_targeting(harness.world_mut(), &second_wave);
    for _ in 0..4 {
        if second_wave_reservations.is_empty() {
            break;
        }
        harness.advance_seconds(1);
        second_wave_reservations = reservations_targeting(harness.world_mut(), &second_wave);
    }
    assert!(
        second_wave_reservations.is_empty(),
        "second target-despawn wave should clear reservations for removed facets"
    );

    let surviving_facets = harvest_facets[8..].to_vec();
    let churned_facets = first_wave
        .union(&second_wave)
        .copied()
        .collect::<HashSet<_>>();

    for _ in 0..60 {
        harness.advance_seconds(1);
        let active_survivor_jobs = harvest_jobs_for_sources(
            harness.world_mut(),
            settlement,
            &facet_set,
        )
        .into_iter()
        .filter(|job| {
            matches!(job.source, JobEndpoint::Entity(source) if surviving_facets.contains(&source))
                && !job.lifecycle.is_terminal()
        })
        .count();
        let remaining_stock = total_node_stock(harness.world(), &surviving_facets, sticks);
        let carried = total_inventory_amount(harness.world(), &workers, sticks);
        if active_survivor_jobs == 0 && remaining_stock == 0 && carried == 0 {
            break;
        }
    }

    let churned_jobs = harvest_jobs_for_sources(harness.world_mut(), settlement, &churned_facets)
        .into_iter()
        .filter(|job| !job.lifecycle.is_terminal())
        .collect::<Vec<_>>();
    let active_survivor_jobs = harvest_jobs_for_sources(
        harness.world_mut(),
        settlement,
        &facet_set,
    )
    .into_iter()
    .filter(|job| {
        matches!(job.source, JobEndpoint::Entity(source) if surviving_facets.contains(&source))
            && !job.lifecycle.is_terminal()
    })
    .collect::<Vec<_>>();
    let scenario_workers = collect_worker_snapshots(harness.world_mut(), settlement)
        .into_iter()
        .filter(|worker| worker_set.contains(&worker.entity))
        .collect::<Vec<_>>();

    assert!(churned_jobs.is_empty(), "{churned_jobs:?}");
    assert!(
        reservations_targeting(harness.world_mut(), &churned_facets).is_empty(),
        "target churn should not leave reservations on removed harvest facets"
    );
    assert!(
        total_node_stock(harness.world(), &surviving_facets, sticks) < 32,
        "{active_survivor_jobs:?}"
    );
    assert_eq!(
        total_inventory_amount(harness.world(), &workers, sticks),
        0,
        "{scenario_workers:?}"
    );
    assert!(active_survivor_jobs.is_empty(), "{active_survivor_jobs:?}");
    assert!(
        scenario_workers.iter().all(|worker| {
            worker.claimed_jobs.is_empty() && worker.carried_resources.is_empty()
        }),
        "{scenario_workers:?}"
    );
    assert!(capture_entity_resource_amount(harness.world(), storage, sticks).unwrap_or(0) > 0);
}

#[test]
fn rest_scenario_without_shelter_rests_in_place_until_recovered_then_returns_to_work() {
    let mut app = bootstrapped_gameplay_app_with_authored_start(
        crate::gameplay::world::scenario_ids::SANDBOX,
    );
    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .expect("sandbox scenario should keep one player settlement");
    let entities = configure_rest_cycle_scenario(
        app.world_mut(),
        settlement,
        RestScenarioShelterMode::InPlace,
        95.0,
    );
    crate::gameplay::testing::runtime::run_update_step(&mut app);

    let observation = observe_rest_cycle_scenario(&mut app, entities, 20);

    assert!(
        observation.rest_seconds >= 2,
        "in-place rest should span multiple gameplay seconds: {observation:?}"
    );
    assert!(
        !observation.rested_inside_any_building,
        "in-place rest should not wrap the citizen in a building: {observation:?}"
    );
    assert_eq!(
        observation.rest_positions,
        HashSet::from([entities.start]),
        "in-place rest should keep the citizen at the current cell: {observation:?}"
    );
    assert!(
        observation
            .first_work_rest_exhaustion
            .is_some_and(|rest| rest <= 5.0),
        "the citizen should only return to work after nearly full recovery: {observation:?}"
    );
    assert!(
        observation.stored_sticks > 0,
        "the citizen should resume harvesting after in-place rest: {observation:?}"
    );
}

#[test]
fn rest_scenario_prefers_assigned_home_over_nearer_shelter_then_returns_to_work() {
    let mut app = bootstrapped_gameplay_app_with_authored_start(
        crate::gameplay::world::scenario_ids::SANDBOX,
    );
    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .expect("sandbox scenario should keep one player settlement");
    let entities = configure_rest_cycle_scenario(
        app.world_mut(),
        settlement,
        RestScenarioShelterMode::ResidencePreferred,
        95.0,
    );
    crate::gameplay::testing::runtime::run_update_step(&mut app);

    let observation = observe_rest_cycle_scenario(&mut app, entities, 40);

    assert!(
        observation.rest_seconds >= 2,
        "timed shelter rest should span multiple gameplay seconds: {observation:?}"
    );
    assert!(
        observation.rested_inside_home,
        "the citizen should rest inside the assigned home: {observation:?}"
    );
    assert!(
        !observation.rested_inside_nearby_shelter,
        "the citizen should not pick the nearer generic shelter over their residence: {observation:?}"
    );
    assert!(
        observation
            .first_work_rest_exhaustion
            .is_some_and(|rest| rest <= 5.0),
        "the citizen should only return to work after nearly full recovery: {observation:?}"
    );
    assert!(
        observation.first_work_second.is_some()
            && matches!(
                observation.final_intention,
                Some(CurrentIntention::ExecuteSettlementJob(_))
            ),
        "the citizen should resume harvesting after home rest: {observation:?}"
    );
}

#[test]
fn night_rest_rhythm_sends_noncritical_citizens_home_before_work() {
    let mut app = bootstrapped_gameplay_app_with_authored_start(
        crate::gameplay::world::scenario_ids::SANDBOX,
    );
    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .expect("sandbox scenario should keep one player settlement");
    let entities = configure_rest_cycle_scenario(
        app.world_mut(),
        settlement,
        RestScenarioShelterMode::ResidencePreferred,
        50.0,
    );
    crate::gameplay::testing::runtime::run_update_step(&mut app);

    let observation = observe_rest_cycle_scenario(&mut app, entities, 30);

    assert!(
        observation.rest_seconds >= 1,
        "scheduled night rest should produce at least one timed rest slice before work resumes: {observation:?}"
    );
    assert!(
        observation.rested_inside_home,
        "night rest should still route through the assigned home: {observation:?}"
    );
    assert!(
        !observation.rested_inside_nearby_shelter,
        "night rest should not downgrade into the nearer generic shelter: {observation:?}"
    );
    assert!(
        observation
            .first_work_rest_exhaustion
            .is_some_and(|rest| rest <= 5.0),
        "scheduled sleep should complete a full rest cycle before work resumes: {observation:?}"
    );
    assert!(
        observation
            .first_work_second
            .is_some_and(|second| second > 1),
        "scheduled sleep should happen before the citizen returns to work: {observation:?}"
    );
}
