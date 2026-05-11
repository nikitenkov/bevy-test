use strum::IntoEnumIterator;

use super::super::bootstrap::scenario_settlements;
use super::contracts::{
    assert_scenario_bootstrap_manifest_contract, assert_scenario_storage_manifest_matches_authored,
    assert_scenario_world_fixture_contract,
};
use super::snapshots::{
    ScenarioQueuedBuildSnapshot, ScenarioStarterStashSnapshot, count_open_jobs,
    settlement_queued_build_snapshots, starter_stash_snapshot,
};
use crate::gameplay::construction::catalog::try_building_footprint;
use crate::gameplay::construction::validate_building_placement;
use crate::gameplay::jobs::JobKind;
use crate::gameplay::settlement::{
    BelongsToSettlement, Building, Citizen, SettlementLaborPriorities, SettlementResourceTargets,
    SettlementStorageSummary, SettlementUnlockState, WorkCategory,
};
use crate::gameplay::world::bootstrap::contracts::{
    AuthoredScenarioStorageAnchor, authored_scenario_contract,
};
use crate::gameplay::world::{GridPosition, NavigationGrid};
use crate::prelude::*;

#[derive(Debug, Clone)]
pub struct ScenarioBootstrapContractExpectations {
    pub open_job_minima: &'static [(JobKind, usize)],
    pub follow_up_building: crate::gameplay::construction::prelude::BuildingContentId,
    pub follow_up_anchor: GridPosition,
}

pub fn assert_scenario_unlock_posture(world: &mut World, settlement: Entity, scenario_id: &str) {
    let authored = authored_scenario_contract(scenario_id);
    let unlock_state = world
        .get::<SettlementUnlockState>(settlement)
        .expect("scenario settlement should expose unlock state");
    assert_eq!(unlock_state.iter().count(), authored.player.unlocks.len());
    for unlock in authored.player.unlocks {
        assert!(unlock_state.is_unlocked(unlock));
    }

    if let Some(expected_needs) = authored.player.needs {
        let actual_needs = world
            .query::<(&BelongsToSettlement, &crate::gameplay::ai::Needs)>()
            .iter(world)
            .find_map(|(belongs_to, needs)| {
                (belongs_to.settlement() == settlement).then_some(needs.clone())
            })
            .expect("scenario should seed player needs when authored");
        assert_eq!(actual_needs, expected_needs);
    }
}

pub fn assert_scenario_logistics_posture(world: &mut World, settlement: Entity, scenario_id: &str) {
    let authored = authored_scenario_contract(scenario_id);

    assert_scenario_storage_manifest_matches_authored(world, scenario_id);

    let summary = world
        .get::<SettlementStorageSummary>(settlement)
        .expect("scenario settlement should expose storage summary");
    let starter_stash = authored_starter_stash(scenario_id);
    for entry in &starter_stash.contents {
        let actual = summary
            .get(test_resource_catalog().resolve(&entry.resource).unwrap())
            .unwrap_or_else(|| panic!("storage summary should track {:?}", entry.resource));
        assert_eq!(actual.fetchable_public, entry.amount);
        assert!(actual.total_owned >= entry.amount);
        assert_eq!(
            actual.total_owned,
            actual.fetchable_public + actual.reserved_or_committed
        );
    }

    let targets = world
        .get::<SettlementResourceTargets>(settlement)
        .expect("scenario settlement should expose resource targets");
    assert_eq!(
        targets.reserve_days(),
        crate::gameplay::settlement::DEFAULT_SETTLEMENT_RESERVE_DAYS
    );
    let expected_targets = expected_resource_targets(scenario_id);
    for (resource, _) in test_resource_catalog().tracked_target_roster() {
        assert_eq!(targets.get(resource), expected_targets.get(resource));
    }

    let priorities = world
        .get::<SettlementLaborPriorities>(settlement)
        .expect("scenario settlement should expose labor priorities");
    let expected_priorities = expected_labor_priorities(scenario_id);
    for category in WorkCategory::iter() {
        assert_eq!(priorities.get(category), expected_priorities.get(category));
    }

    for buffer_seed in authored.player.workstation_buffers {
        let building = world
            .query_filtered::<(Entity, &GridPosition), With<Building>>()
            .iter(world)
            .find_map(|(entity, position)| {
                (*position == buffer_seed.building_position).then_some(entity)
            })
            .unwrap_or_else(|| {
                panic!(
                    "scenario should seed workstation buffers for building at {:?}",
                    buffer_seed.building_position
                )
            });
        let (buffers, workbenches) = {
            let mut workstation_queries = SystemState::<(
                crate::gameplay::construction::workstation::WorkstationBufferQueries,
                crate::gameplay::construction::workstation::WorkstationWorkbenchQueries,
            )>::new(world);
            let (workstation_buffer_queries, workstation_workbench_queries) =
                workstation_queries.get(world);
            (
                workstation_buffer_queries.snapshot(building),
                workstation_workbench_queries.snapshots(building),
            )
        };
        let buffers = buffers.unwrap_or_else(|| {
            panic!(
                "scenario should expose runtime workstation buffers for building at {:?}",
                buffer_seed.building_position
            )
        });
        for entry in buffer_seed.inputs {
            let resource_id = test_resource_catalog().resolve(&entry.resource).unwrap();
            let workbench_amount: u32 = workbenches
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .map(|workbench| workbench.inventory.amount(resource_id))
                .sum();
            assert_eq!(
                buffers.input().amount(resource_id) + workbench_amount,
                entry.amount
            );
        }
    }

    let outpost = scenario_settlements(world).outpost;
    let outpost_targets = world
        .get::<SettlementResourceTargets>(outpost)
        .expect("scenario outpost should expose dormant storage targets");
    assert_eq!(
        outpost_targets,
        &SettlementResourceTargets::dormant_outpost(&test_resource_catalog())
    );
}

pub fn assert_starter_stash_matches_authored(world: &mut World, scenario_id: &str) {
    let starter_stash = authored_starter_stash(scenario_id);
    let expected = ScenarioStarterStashSnapshot {
        access: starter_stash.access,
        position: starter_stash.position,
        contents: starter_stash.contents,
    };

    assert_eq!(starter_stash_snapshot(world), expected);
}

pub fn assert_bootstrapped_build_queue_posture(world: &mut World, settlement: Entity) {
    let queued = settlement_queued_build_snapshots(world, settlement);
    let mut sites = world
        .query_filtered::<(
            &BelongsToSettlement,
            &crate::gameplay::construction::prelude::ConstructionTarget,
            &crate::gameplay::construction::prelude::ConstructionState,
            &GridPosition,
        ), With<crate::gameplay::settlement::ConstructionSite>>()
        .iter(world)
        .filter_map(|(belongs_to, target, state, position)| {
            (belongs_to.settlement() == settlement).then_some(ScenarioQueuedBuildSnapshot {
                building: target.0.clone(),
                position: *position,
                state: *state,
            })
        })
        .collect::<Vec<_>>();
    sites.sort_unstable_by_key(|snapshot| {
        (
            snapshot.building.clone(),
            snapshot.position.0.y,
            snapshot.position.0.x,
        )
    });

    assert_eq!(queued, sites);
}

pub fn assert_bootstrapped_build_placement_affordance(
    world: &mut World,
    settlement: Entity,
    building: crate::gameplay::construction::prelude::BuildingContentId,
    anchor: GridPosition,
) {
    let navigation = world
        .query_filtered::<&NavigationGrid, With<crate::gameplay::world::WorldMap>>()
        .single(world)
        .expect("scenario should expose a handcrafted navigation grid")
        .clone();
    let construction_catalog =
        world.resource::<crate::gameplay::construction::prelude::ConstructionCatalog>();
    let footprint = try_building_footprint(
        construction_catalog,
        &building,
        anchor,
        navigation.cell_size(),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let placement = validate_building_placement(&navigation, footprint).unwrap_or_else(|reason| {
        panic!("expected {building:?} to be placeable at {anchor:?}: {reason:?}")
    });

    let reachable = world
        .query_filtered::<(&BelongsToSettlement, &GridPosition), With<Citizen>>()
        .iter(world)
        .filter(|(belongs_to, _position)| belongs_to.settlement() == settlement)
        .any(|(_belongs_to, position)| {
            placement
                .interaction_cells
                .iter()
                .any(|cell| navigation.find_path(*position, *cell).is_some())
        });
    assert!(
        reachable,
        "expected at least one player citizen to reach a placement interaction cell for {building:?} at {anchor:?}"
    );
}

pub fn assert_open_job_minima(world: &mut World, minima: &[(JobKind, usize)]) {
    for &(kind, minimum) in minima {
        assert!(
            count_open_jobs(world, kind) >= minimum,
            "expected at least {minimum} open {kind:?} jobs"
        );
    }
}

pub fn assert_shared_scenario_bootstrap_contracts(
    world: &mut World,
    scenario_id: &str,
    expectations: ScenarioBootstrapContractExpectations,
) {
    let settlement = scenario_settlements(world).player;
    crate::gameplay::jobs::seed_bootstrapped_job_planning_runtime(world);

    assert_scenario_bootstrap_manifest_contract(world, scenario_id);
    assert_scenario_world_fixture_contract(world, scenario_id);
    assert_scenario_unlock_posture(world, settlement, scenario_id);
    assert_scenario_logistics_posture(world, settlement, scenario_id);
    assert_open_job_minima(world, expectations.open_job_minima);
    assert_starter_stash_matches_authored(world, scenario_id);
    assert_bootstrapped_build_queue_posture(world, settlement);
    assert_bootstrapped_build_placement_affordance(
        world,
        settlement,
        expectations.follow_up_building,
        expectations.follow_up_anchor,
    );
}

fn authored_starter_stash(scenario_id: &str) -> AuthoredScenarioStorageAnchor {
    let authored = authored_scenario_contract(scenario_id);
    authored
        .manifest
        .storage_anchors
        .iter()
        .find(|anchor| anchor.position == authored.player.stash_position)
        .cloned()
        .expect("authored scenario should expose the starter stash")
}

fn expected_resource_targets(scenario_id: &str) -> SettlementResourceTargets {
    let authored = authored_scenario_contract(scenario_id);
    let catalog = test_resource_catalog();
    let mut expected = SettlementResourceTargets::from_catalog(&catalog);
    for entry in authored.player.resource_targets {
        let resource_id = catalog.resolve(&entry.resource).unwrap();
        expected.set(resource_id, entry.amount);
    }
    expected
}

fn expected_labor_priorities(scenario_id: &str) -> SettlementLaborPriorities {
    let authored = authored_scenario_contract(scenario_id);
    let mut priorities = SettlementLaborPriorities::default();
    for priority in authored.player.labor_priorities {
        priorities.set(priority.category, priority.priority);
    }
    priorities
}
