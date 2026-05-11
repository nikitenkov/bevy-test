use std::time::Duration;

use super::super::support::bootstrap::bootstrapped_scenario_app;
use super::super::support::probes::run_sandbox_first_winter_acceptance_probe;
use super::super::support::runtime::run_gameplay_loop_steps;
use super::fixtures::SANDBOX_FIRST_WINTER_SECONDS;
use crate::gameplay::ai::{ConsumeCarriedResource, ConsumeCarriedResourceWork};
use crate::gameplay::catalog::test_resource_taxonomy_query_service;
use crate::gameplay::catalog::vanilla_ids::resource_semantics;
use crate::gameplay::construction::components::RemainingConstructionWork;
use crate::gameplay::construction::prelude::{Building, BuildingContentId, ConstructionTarget};
use crate::gameplay::economy::{ResourceNodeStock, SeasonalNodeStatus};
use crate::gameplay::read_model::diagnostics::SettlementAlertKind;
use crate::gameplay::settlement::{BelongsToSettlement, StarterStash};
use crate::gameplay::testing::autonomy::clear_settlement_food_stock;
use crate::gameplay::testing::capture::collect_settlement_job_snapshots;
use crate::gameplay::testing::inspectors::{
    collect_citizen_snapshots, collect_worker_snapshots, format_worker_snapshot,
};
use crate::gameplay::world::scenario_ids;
use crate::gameplay::world::{
    ForestLifecycleStage, GameTime, GameTimeConfig, GridPosition, PendingWholeNodeRespawn,
    ResourceNode, ResourceNodeKind, Season, WorldSeasonState,
};
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
struct WinterBarleyProbeSample {
    second: u32,
    season: Season,
    ready_food_owned: u32,
    barley_owned: u32,
    public_barley_owned: u32,
    barley_activity_citizens: Vec<String>,
}

fn is_ready_non_emergency_food(
    resource_catalog: &crate::gameplay::economy::ResourceCatalog,
    resource: crate::gameplay::economy::ResourceId,
) -> bool {
    test_resource_taxonomy_query_service().is_directly_consumable_food(resource_catalog, resource)
        && !resource_catalog.has_semantic(resource, resource_semantics::LAST_RESORT_EDIBLE)
}

fn collect_winter_barley_probe_sample(
    world: &mut World,
    settlement: Entity,
    second: u32,
) -> WinterBarleyProbeSample {
    let resource_catalog = world
        .resource::<crate::gameplay::economy::ResourceCatalog>()
        .clone();
    let barley = test_id("barley_sheaf");
    let season = world.resource::<WorldSeasonState>().current();
    let mut ready_food_owned: u32 = 0;
    let mut barley_owned: u32 = 0;
    let mut public_barley_owned: u32 = 0;

    for (belongs_to, inventory, access) in world
        .query::<(
            &BelongsToSettlement,
            &crate::gameplay::economy::Inventory,
            Option<&crate::gameplay::economy::StorageAccess>,
        )>()
        .iter(world)
    {
        if belongs_to.settlement() != settlement {
            continue;
        }

        for (resource, amount) in inventory.iter() {
            if is_ready_non_emergency_food(&resource_catalog, resource) {
                ready_food_owned = ready_food_owned.saturating_add(amount);
            }
        }

        let inventory_barley = inventory.amount(barley);
        barley_owned = barley_owned.saturating_add(inventory_barley);
        if access == Some(&crate::gameplay::economy::StorageAccess::Public) {
            public_barley_owned = public_barley_owned.saturating_add(inventory_barley);
        }
    }

    let mut barley_activity_citizens = collect_citizen_snapshots(world)
        .into_iter()
        .filter(|snapshot| snapshot.settlement == Some(settlement))
        .filter_map(|snapshot| {
            let activity = snapshot.current_activity.as_ref()?;
            let timed = activity
                .as_timed::<ConsumeCarriedResourceWork>()
                .is_some_and(|activity| activity.resource == barley);
            let instant = activity
                .as_instant::<ConsumeCarriedResource>()
                .is_some_and(|activity| activity.resource == barley);
            (timed || instant).then(|| {
                snapshot
                    .name
                    .unwrap_or_else(|| format!("{:?}", snapshot.entity))
            })
        })
        .collect::<Vec<_>>();
    barley_activity_citizens.sort();

    WinterBarleyProbeSample {
        second,
        season,
        ready_food_owned,
        barley_owned,
        public_barley_owned,
        barley_activity_citizens,
    }
}

fn exhaust_ready_food_for_settlement(world: &mut World, settlement: Entity) {
    let resource_catalog = world
        .resource::<crate::gameplay::economy::ResourceCatalog>()
        .clone();
    let mut query = world.query::<(
        &BelongsToSettlement,
        &mut crate::gameplay::economy::Inventory,
    )>();
    for (belongs_to, mut inventory) in query.iter_mut(world) {
        if belongs_to.settlement() != settlement {
            continue;
        }

        let ready_foods = inventory
            .iter()
            .filter_map(|(resource, amount)| {
                is_ready_non_emergency_food(&resource_catalog, resource)
                    .then_some((resource, amount))
            })
            .collect::<Vec<_>>();
        for (resource, amount) in ready_foods {
            inventory.remove(resource, amount);
        }
    }
}

fn seed_autumn_barley_reserve(world: &mut World, settlement: Entity, amount: u32) {
    let current_time = *world.resource::<GameTime>();
    let config = *world.resource::<GameTimeConfig>();
    let mut query = world.query_filtered::<(
        &BelongsToSettlement,
        &mut crate::gameplay::economy::Inventory,
    ), With<StarterStash>>();
    let (_, mut inventory) = query
        .iter_mut(world)
        .find(|(belongs_to, _)| belongs_to.settlement() == settlement)
        .expect("sandbox probe should find the starter stash public storage");
    inventory.add_at_time(test_id("barley_sheaf"), amount, current_time, &config);
}

fn format_winter_barley_probe_trace(samples: &[WinterBarleyProbeSample]) -> String {
    samples
        .iter()
        .rev()
        .take(16)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|sample| {
            format!(
                "t={:>3}s season={:?} ready={} barley={} public_barley={} barley_activity={:?}",
                sample.second,
                sample.season,
                sample.ready_food_owned,
                sample.barley_owned,
                sample.public_barley_owned,
                sample.barley_activity_citizens
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct GrainAutonomyProbeSample {
    second: u32,
    public_barley_sheaf: u32,
    public_barley_grain: u32,
    public_barley_porridge: u32,
    total_barley_grain: u32,
    total_barley_porridge: u32,
    thresh_job_count: usize,
    porridge_job_count: usize,
    porridge_activity_citizens: Vec<String>,
}

fn settlement_resource_amount(
    world: &mut World,
    settlement: Entity,
    resource: crate::gameplay::economy::ResourceId,
) -> u32 {
    world
        .query::<(&BelongsToSettlement, &crate::gameplay::economy::Inventory)>()
        .iter(world)
        .filter(|(belongs_to, _)| belongs_to.settlement() == settlement)
        .map(|(_, inventory)| inventory.amount(resource))
        .sum()
}

fn settlement_public_resource_amount(
    world: &mut World,
    settlement: Entity,
    resource: crate::gameplay::economy::ResourceId,
) -> u32 {
    world
        .query::<(
            &BelongsToSettlement,
            &crate::gameplay::economy::Inventory,
            &crate::gameplay::economy::StorageAccess,
        )>()
        .iter(world)
        .filter(|(belongs_to, _, access)| {
            belongs_to.settlement() == settlement
                && **access == crate::gameplay::economy::StorageAccess::Public
        })
        .map(|(_, inventory, _)| inventory.amount(resource))
        .sum()
}

fn collect_grain_autonomy_probe_sample(
    world: &mut World,
    settlement: Entity,
    second: u32,
) -> GrainAutonomyProbeSample {
    let barley_sheaf = test_id("barley_sheaf");
    let barley_grain = test_id("barley_grain");
    let barley_porridge = test_id("barley_porridge");
    let jobs = collect_settlement_job_snapshots(world, settlement);
    let mut porridge_activity_citizens = collect_citizen_snapshots(world)
        .into_iter()
        .filter(|snapshot| snapshot.settlement == Some(settlement))
        .filter_map(|snapshot| {
            let activity = snapshot.current_activity.as_ref()?;
            let timed = activity
                .as_timed::<ConsumeCarriedResourceWork>()
                .is_some_and(|activity| activity.resource == barley_porridge);
            let instant = activity
                .as_instant::<ConsumeCarriedResource>()
                .is_some_and(|activity| activity.resource == barley_porridge);
            (timed || instant).then(|| {
                snapshot
                    .name
                    .unwrap_or_else(|| format!("{:?}", snapshot.entity))
            })
        })
        .collect::<Vec<_>>();
    porridge_activity_citizens.sort();

    GrainAutonomyProbeSample {
        second,
        public_barley_sheaf: settlement_public_resource_amount(world, settlement, barley_sheaf),
        public_barley_grain: settlement_public_resource_amount(world, settlement, barley_grain),
        public_barley_porridge: settlement_public_resource_amount(
            world,
            settlement,
            barley_porridge,
        ),
        total_barley_grain: settlement_resource_amount(world, settlement, barley_grain),
        total_barley_porridge: settlement_resource_amount(world, settlement, barley_porridge),
        thresh_job_count: jobs
            .iter()
            .filter(|job| {
                job.recipe
                    == Some(crate::gameplay::jobs::JobRecipe(
                        crate::gameplay::crafting::THRESH_BARLEY_SHEAVES,
                    ))
            })
            .count(),
        porridge_job_count: jobs
            .iter()
            .filter(|job| {
                job.recipe
                    == Some(crate::gameplay::jobs::JobRecipe(
                        crate::gameplay::crafting::COOK_BARLEY_PORRIDGE,
                    ))
            })
            .count(),
        porridge_activity_citizens,
    }
}

fn format_grain_autonomy_probe_trace(samples: &[GrainAutonomyProbeSample]) -> String {
    samples
        .iter()
        .rev()
        .take(20)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|sample| {
            format!(
                "t={:>3}s public[sheaf={}, grain={}, porridge={}] total[grain={}, porridge={}] jobs[thresh={}, porridge={}] porridge_activity={:?}",
                sample.second,
                sample.public_barley_sheaf,
                sample.public_barley_grain,
                sample.public_barley_porridge,
                sample.total_barley_grain,
                sample.total_barley_porridge,
                sample.thresh_job_count,
                sample.porridge_job_count,
                sample.porridge_activity_citizens,
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn grain_autonomy_failure_context(
    world: &mut World,
    settlement: Entity,
    samples: &[GrainAutonomyProbeSample],
) -> String {
    let jobs = collect_settlement_job_snapshots(world, settlement);
    let workers = collect_worker_snapshots(world, settlement)
        .iter()
        .map(format_worker_snapshot)
        .collect::<Vec<_>>();
    format!(
        "trace:\n{}\n\njobs={jobs:#?}\n\nworkers={workers:#?}",
        format_grain_autonomy_probe_trace(samples),
    )
}

fn complete_seeded_campfire(app: &mut App, settlement: Entity) {
    let campfire_site = {
        let world = app.world_mut();
        world
            .query::<(Entity, &BelongsToSettlement, &ConstructionTarget)>()
            .iter(world)
            .find_map(|(entity, belongs_to, target)| {
                (belongs_to.settlement() == settlement
                    && *target == ConstructionTarget(BuildingContentId::from("campfire")))
                .then_some(entity)
            })
            .expect("sandbox grain probe should find the seeded campfire site")
    };

    {
        let world = app.world_mut();
        let mut site = world.entity_mut(campfire_site);
        let mut inventory = site
            .get_mut::<crate::gameplay::economy::Inventory>()
            .expect("campfire site should expose an inventory");
        inventory.add_stable(test_id("sticks"), 12);
        inventory.add_stable(test_id("stone"), 8);
        *site
            .get_mut::<RemainingConstructionWork>()
            .expect("campfire site should expose remaining work") = RemainingConstructionWork(0);
    }

    crate::gameplay::testing::runtime::run_fixed_steps(app, 1, Duration::from_secs(1));
    app.update();

    let has_campfire = {
        let world = app.world_mut();
        world
            .query::<(&BelongsToSettlement, &Building)>()
            .iter(world)
            .any(|(belongs_to, building)| {
                belongs_to.settlement() == settlement
                    && *building.content_id() == BuildingContentId::from("campfire")
            })
    };
    assert!(
        has_campfire,
        "sandbox grain probe should promote the seeded campfire into an active building"
    );
}

fn configure_grain_autonomy_probe(app: &mut App, settlement: Entity) {
    complete_seeded_campfire(app, settlement);
    clear_settlement_food_stock(app, settlement);
    seed_autumn_barley_reserve(app.world_mut(), settlement, 6);

    {
        let world = app.world_mut();
        world
            .entity_mut(settlement)
            .remove::<crate::gameplay::world::bootstrap::ScenarioProgressionState>();
        let mut priorities = world
            .get_mut::<SettlementLaborPriorities>(settlement)
            .expect("sandbox settlement should expose labor priorities");
        priorities.set(WorkCategory::Processing, 5);
        priorities.set(WorkCategory::Hauling, 5);
        priorities.set(WorkCategory::Gathering, 1);

        let citizens = world
            .query_filtered::<Entity, With<crate::gameplay::settlement::Citizen>>()
            .iter(world)
            .filter(|entity| {
                world
                    .get::<BelongsToSettlement>(*entity)
                    .is_some_and(|belongs_to| belongs_to.settlement() == settlement)
            })
            .collect::<Vec<_>>();
        for citizen in citizens {
            let mut needs = world
                .get_mut::<Needs>(citizen)
                .expect("sandbox citizens should expose needs");
            let hunger = needs.get_mut(crate::gameplay::ai::need_ids::HUNGER);
            hunger.max = 1000.0;
            hunger.critical_threshold = 800.0;
            hunger.current = 0.0;
        }
    }

    app.update();
}

fn force_settlement_hunger_critical(world: &mut World, settlement: Entity) {
    let citizens = world
        .query_filtered::<Entity, With<crate::gameplay::settlement::Citizen>>()
        .iter(world)
        .filter(|entity| {
            world
                .get::<BelongsToSettlement>(*entity)
                .is_some_and(|belongs_to| belongs_to.settlement() == settlement)
        })
        .collect::<Vec<_>>();
    for citizen in citizens {
        let mut needs = world
            .get_mut::<Needs>(citizen)
            .expect("sandbox citizens should expose needs");
        let max = needs.get(crate::gameplay::ai::need_ids::HUNGER).max;
        needs.get_mut(crate::gameplay::ai::need_ids::HUNGER).current = max;
    }
}

#[test]
fn sandbox_bootstraps_wild_barley_patches_with_authored_stock() {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    let world = app.world_mut();
    let node_catalog = crate::gameplay::economy::test_support::test_node_catalog();
    let mut barley_patches = 0;
    let mut total_barley_sheaf = 0;
    let mut query = world.query_filtered::<(Entity, &ResourceNodeKind), With<ResourceNode>>();
    let nodes = query
        .iter(world)
        .map(|(entity, kind)| (entity, *kind))
        .collect::<Vec<_>>();

    for (entity, kind) in nodes {
        let definition = kind.definition(&node_catalog);
        if !definition.has_role(node_roles::GRAIN_SOURCE) {
            continue;
        }

        let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
            world,
            |resolver| resolver.harvest_source_state_for_resource(entity, test_id("barley_sheaf")),
        )
        .expect("grain source should expose a barley-sheaf facet");
        let stock = source.primary_facet().stock();
        let seasonal_state = source.primary_facet().seasonal_state();
        assert_eq!(stock.resource(), test_id("barley_sheaf"));
        assert!(
            source.primary_facet().renewal().is_none(),
            "grain sources should rely on annual restock rather than ordinary renewal"
        );
        assert_ne!(
            seasonal_state.map(|state| state.status()),
            Some(SeasonalNodeStatus::Dormant)
        );
        barley_patches += 1;
        total_barley_sheaf += stock.remaining();
    }

    assert_eq!(barley_patches, 2);
    assert_eq!(total_barley_sheaf, 16);
}

#[test]
fn sandbox_starter_stash_starts_with_ready_food_and_no_stocked_grain_chain_food() {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    let settlement = super::fixtures::player_settlement(app.world_mut());
    let snapshot = crate::gameplay::read_model::testing::collect_read_model_snapshot_from_world(
        app.world_mut(),
    );

    assert_eq!(
        settlement_public_resource_amount(app.world_mut(), settlement, test_id("cooked_fish")),
        10
    );
    assert_eq!(
        settlement_public_resource_amount(app.world_mut(), settlement, test_id("dried_fish")),
        18
    );
    assert_eq!(
        settlement_public_resource_amount(app.world_mut(), settlement, test_id("barley_sheaf")),
        0
    );
    assert_eq!(
        settlement_public_resource_amount(app.world_mut(), settlement, test_id("barley_grain")),
        0
    );
    assert_eq!(
        settlement_public_resource_amount(app.world_mut(), settlement, test_id("barley_porridge"),),
        0
    );
    assert!(
        snapshot
            .frame
            .diagnostics
            .alert_context
            .is_some_and(|context| context.fetchable_food > 0),
        "sandbox should start with fetchable ready food instead of blocked potential only: {snapshot:?}"
    );
    assert!(
        !snapshot
            .frame
            .diagnostics
            .alerts
            .iter()
            .any(|alert| alert.kind == SettlementAlertKind::NoReadyFood),
        "sandbox should not start in a no-edible-food state: {snapshot:?}"
    );
}

#[test]
fn sandbox_winter_barley_probe_preserves_reserves_until_ready_food_is_exhausted() {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    let settlement = super::fixtures::player_settlement(app.world_mut());
    seed_autumn_barley_reserve(app.world_mut(), settlement, 4);
    let mut samples = Vec::new();
    let mut observation_second = None;
    let mut barley_at_exhaustion = None;
    let mut saw_barley_activity_after_exhaustion = false;
    let mut saw_barley_consumption_after_exhaustion = false;

    for second in 1..=(SANDBOX_FIRST_WINTER_SECONDS + 120) {
        if observation_second.is_some() {
            exhaust_ready_food_for_settlement(app.world_mut(), settlement);
        }

        run_gameplay_loop_steps(&mut app, 1, Duration::from_secs(1));

        let sample = collect_winter_barley_probe_sample(app.world_mut(), settlement, second);
        if observation_second.is_none() {
            if sample.ready_food_owned > 0 {
                assert!(
                    sample.barley_activity_citizens.is_empty(),
                    "sandbox citizens should not start chewing barley while ready food remains available; trace:\n{}",
                    format_winter_barley_probe_trace(
                        &[samples.clone(), vec![sample.clone()]].concat()
                    )
                );
            }

            if sample.season == Season::Winter
                && sample.ready_food_owned > 0
                && sample.public_barley_owned > 0
            {
                observation_second = Some(second);
                barley_at_exhaustion = Some(sample.barley_owned);
            }
        } else {
            saw_barley_activity_after_exhaustion |=
                sample.ready_food_owned == 0 && !sample.barley_activity_citizens.is_empty();
            saw_barley_consumption_after_exhaustion |= sample.ready_food_owned == 0
                && sample.barley_owned < barley_at_exhaustion.unwrap_or_default();
        }
        samples.push(sample);

        if saw_barley_activity_after_exhaustion && saw_barley_consumption_after_exhaustion {
            break;
        }
    }

    assert!(
        observation_second.is_some(),
        "sandbox should carry the seeded autumn barley reserve and ready food into winter before the probe exhausts ordinary meals; trace:\n{}",
        format_winter_barley_probe_trace(&samples)
    );
    assert!(
        saw_barley_activity_after_exhaustion,
        "sandbox should start chewing or eating barley once ready food is exhausted; trace:\n{}",
        format_winter_barley_probe_trace(&samples)
    );
    assert!(
        saw_barley_consumption_after_exhaustion,
        "sandbox should actually consume barley once ready food is exhausted; trace:\n{}",
        format_winter_barley_probe_trace(&samples)
    );
}

#[test]
fn sandbox_grain_pipeline_runs_from_sheaves_to_porridge_under_autonomy() {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    let settlement = super::fixtures::player_settlement(app.world_mut());
    configure_grain_autonomy_probe(&mut app, settlement);

    let initial = collect_grain_autonomy_probe_sample(app.world_mut(), settlement, 0);
    assert_eq!(initial.total_barley_grain, 0);
    assert_eq!(initial.total_barley_porridge, 0);

    let mut samples = vec![initial];
    let mut saw_thresh_job = false;
    let mut saw_grain_output = false;
    let mut saw_porridge_job = false;
    let mut saw_porridge_in_public_storage = false;
    let mut porridge_observation_total = None;
    let mut saw_porridge_activity = false;
    let mut saw_porridge_consumption = false;

    for second in 1..=180 {
        run_gameplay_loop_steps(&mut app, 1, Duration::from_secs(1));

        let sample = collect_grain_autonomy_probe_sample(app.world_mut(), settlement, second);
        saw_thresh_job |= sample.thresh_job_count > 0;
        saw_grain_output |= sample.total_barley_grain > 0;
        saw_porridge_job |= sample.porridge_job_count > 0;
        saw_porridge_in_public_storage |= sample.public_barley_porridge > 0;

        if porridge_observation_total.is_none() && sample.public_barley_porridge > 0 {
            porridge_observation_total = Some(sample.total_barley_porridge);
            force_settlement_hunger_critical(app.world_mut(), settlement);
        } else if let Some(observed_total) = porridge_observation_total {
            saw_porridge_activity |= !sample.porridge_activity_citizens.is_empty();
            saw_porridge_consumption |= sample.total_barley_porridge < observed_total;
        }

        samples.push(sample);

        if saw_thresh_job
            && saw_grain_output
            && saw_porridge_job
            && saw_porridge_in_public_storage
            && saw_porridge_activity
            && saw_porridge_consumption
        {
            break;
        }
    }

    assert!(
        saw_thresh_job,
        "sandbox grain autonomy probe never created threshing work; {}",
        grain_autonomy_failure_context(app.world_mut(), settlement, &samples)
    );
    assert!(
        saw_grain_output,
        "sandbox grain autonomy probe never produced barley_grain from seeded sheaves; {}",
        grain_autonomy_failure_context(app.world_mut(), settlement, &samples)
    );
    assert!(
        saw_porridge_job,
        "sandbox grain autonomy probe never created a barley porridge cooking job; {}",
        grain_autonomy_failure_context(app.world_mut(), settlement, &samples)
    );
    assert!(
        saw_porridge_in_public_storage,
        "sandbox grain autonomy probe never recovered barley_porridge into public storage; {}",
        grain_autonomy_failure_context(app.world_mut(), settlement, &samples)
    );
    assert!(
        saw_porridge_activity,
        "sandbox hunger behavior never chose barley_porridge after it reached storage; {}",
        grain_autonomy_failure_context(app.world_mut(), settlement, &samples)
    );
    assert!(
        saw_porridge_consumption,
        "sandbox citizens never consumed stored barley_porridge after hunger pressure rose; {}",
        grain_autonomy_failure_context(app.world_mut(), settlement, &samples)
    );
}

#[test]
fn sandbox_survives_the_first_winter_transition_with_dormant_fruit_nodes() {
    let mut probe = run_sandbox_first_winter_acceptance_probe(SANDBOX_FIRST_WINTER_SECONDS);
    let season_state = *probe.app.world().resource::<WorldSeasonState>();
    assert_eq!(season_state.current(), Season::Winter);
    assert_eq!(season_state.next_season(), Season::Spring);

    let world = probe.app.world_mut();
    let node_catalog = crate::gameplay::economy::test_support::test_node_catalog();
    let mut berry_bushes = 0;
    let mut apple_trees = 0;
    let mut fishing_spots = 0;
    let mut barley_patches = 0;
    let mut query = world.query_filtered::<(Entity, &ResourceNodeKind), With<ResourceNode>>();
    let nodes = query
        .iter(world)
        .map(|(entity, kind)| (entity, *kind))
        .collect::<Vec<_>>();
    for (entity, kind) in nodes {
        let definition = kind.definition(&node_catalog);
        if definition.has_role(node_roles::ORCHARD_SOURCE) {
            let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| resolver.harvest_source_state_for_resource(entity, test_id("apples")),
            )
            .expect("orchard source should expose an apple facet");
            let stock = source.primary_facet().stock();
            let seasonal_state = source.primary_facet().seasonal_state();
            apple_trees += 1;
            assert_eq!(stock.resource(), test_id("apples"));
            assert_eq!(
                seasonal_state.map(|state| state.status()),
                Some(SeasonalNodeStatus::Dormant)
            );
            assert_eq!(stock.remaining(), 0);
        } else if definition.has_role(node_roles::BERRY_SOURCE) {
            let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| resolver.harvest_source_state_for_resource(entity, test_id("berries")),
            )
            .expect("berry source should expose a berry facet");
            let stock = source.primary_facet().stock();
            let seasonal_state = source.primary_facet().seasonal_state();
            berry_bushes += 1;
            assert_eq!(
                seasonal_state.map(|state| state.status()),
                Some(SeasonalNodeStatus::Dormant)
            );
            assert_eq!(stock.remaining(), 0);
        } else if definition.has_role(node_roles::FISHING_SOURCE) {
            let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| resolver.harvest_source_state_for_resource(entity, test_id("raw_fish")),
            )
            .expect("fishing source should expose a fish facet");
            let seasonal_state = source.primary_facet().seasonal_state();
            fishing_spots += 1;
            assert_eq!(
                seasonal_state.map(|state| state.status()),
                Some(SeasonalNodeStatus::Reduced)
            );
        } else if definition.has_role(node_roles::GRAIN_SOURCE) {
            let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| {
                    resolver.harvest_source_state_for_resource(entity, test_id("barley_sheaf"))
                },
            )
            .expect("grain source should expose a barley-sheaf facet");
            let stock = source.primary_facet().stock();
            let seasonal_state = source.primary_facet().seasonal_state();
            barley_patches += 1;
            assert_eq!(stock.resource(), test_id("barley_sheaf"));
            assert_eq!(stock.remaining(), 0);
            assert_eq!(
                seasonal_state.map(|state| state.status()),
                Some(SeasonalNodeStatus::Dormant)
            );
        } else if !(definition.has_role(node_roles::RENEWABLE_MATERIAL_SOURCE)
            || definition.has_role(node_roles::TIMBER_SOURCE)
            || definition.has_role(node_roles::STONE_SOURCE)
            || definition.has_role(node_roles::LOOSE_PILE)
            || definition.has_role(node_roles::CARCASS_SOURCE))
        {
            panic!("unexpected sandbox node kind index {}", kind.raw());
        }
    }

    assert_eq!(apple_trees, 1);
    assert_eq!(berry_bushes, 2);
    assert_eq!(fishing_spots, 3);
    assert_eq!(barley_patches, 2);
}

#[test]
fn sandbox_apple_tree_regrows_back_to_a_multi_facet_mature_tree_after_stick_harvest() {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    let world = app.world_mut();
    let current_time = *world.resource::<GameTime>();
    let apple_tree_kind = crate::gameplay::economy::test_support::test_node_kind("apple_tree");
    let apple_tree = world
        .query::<(Entity, &ResourceNodeKind, &GridPosition)>()
        .iter(world)
        .find_map(|(entity, kind, position)| {
            (*kind == apple_tree_kind && *position == GridPosition::new(30, 16)).then_some(entity)
        })
        .expect("sandbox should seed one far apple tree");
    let facets =
        crate::gameplay::world::testing::harvest::with_harvest_source_resolver(world, |resolver| {
            resolver.harvest_source_facets_state(apple_tree)
        })
        .expect("apple tree should expose harvest facets");
    let stick_facet = facets
        .facets()
        .iter()
        .copied()
        .find(|facet| facet.resource() == test_id("sticks"))
        .expect("apple tree should expose a stick facet")
        .entity();
    world
        .entity_mut(stick_facet)
        .insert(ResourceNodeStock::new(test_id("sticks"), 0));

    app.update();

    let stump_pending = {
        let world = app.world_mut();
        world
            .query::<&PendingWholeNodeRespawn>()
            .single(world)
            .cloned()
            .expect("depleted stick facet should create a stump pending record")
    };
    assert_eq!(
        stump_pending.due_time(),
        current_time.advance_by_duration(crate::gameplay::world::GameTimeDuration::from_hours(84))
    );
    assert_eq!(
        app.world().get::<ForestLifecycleStage>(
            stump_pending
                .predecessor_stump()
                .expect("stump pending should keep the stump predecessor"),
        ),
        Some(&ForestLifecycleStage::Stump)
    );

    *app.world_mut().resource_mut::<GameTime>() = stump_pending.due_time();
    app.update();

    let sapling_pending = {
        let world = app.world_mut();
        world
            .query::<&PendingWholeNodeRespawn>()
            .single(world)
            .cloned()
            .expect("stump should advance into a sapling pending record")
    };
    assert_eq!(
        sapling_pending.respawn_forest_stage(),
        Some(ForestLifecycleStage::Mature)
    );
    assert_eq!(
        app.world().get::<ForestLifecycleStage>(
            sapling_pending
                .predecessor_stump()
                .expect("sapling pending should keep the sapling predecessor"),
        ),
        Some(&ForestLifecycleStage::Sapling)
    );

    *app.world_mut().resource_mut::<GameTime>() = sapling_pending.due_time();
    app.update();

    let apple_tree = app
        .world_mut()
        .query::<(
            Entity,
            &ResourceNodeKind,
            &GridPosition,
            &ForestLifecycleStage,
        )>()
        .iter(app.world_mut())
        .find_map(|(entity, kind, position, stage)| {
            (*kind == apple_tree_kind
                && *position == GridPosition::new(30, 16)
                && *stage == ForestLifecycleStage::Mature)
                .then_some(entity)
        })
        .expect("apple tree should regrow back into a mature tree");
    let apple_tree = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
        app.world_mut(),
        |resolver| resolver.harvest_source_facets_state(apple_tree),
    )
    .expect("regrown apple tree should expose both mature harvest facets");
    let apple_facet = apple_tree
        .facets()
        .iter()
        .copied()
        .find(|facet| facet.resource() == test_id("apples"))
        .expect("regrown apple tree should restore its apple facet");
    let stick_facet = apple_tree
        .facets()
        .iter()
        .copied()
        .find(|facet| facet.resource() == test_id("sticks"))
        .expect("regrown apple tree should restore its stick facet");

    assert_eq!(apple_facet.remaining(), 6);
    assert_eq!(stick_facet.remaining(), 4);
    assert_eq!(
        stick_facet.renewal(),
        Some(crate::gameplay::economy::ResourceNodeRenewal::new(
            4,
            1,
            crate::gameplay::world::GameTimeDuration::from_hours(96)
        ))
    );
}
