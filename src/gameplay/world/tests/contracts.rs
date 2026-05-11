use super::support::bootstrap::{
    ScenarioBootstrapContractExpectations, assert_shared_scenario_bootstrap_contracts,
    bootstrapped_scenario_app,
};
use crate::gameplay::construction::catalog::is_building_content_unlocked_for_settlement;
use crate::gameplay::construction::prelude::ConstructionCatalog;
use crate::gameplay::economy::{StorageAccess, test_id};
use crate::gameplay::jobs::JobKind;
use crate::gameplay::settlement::{
    BelongsToSettlement, Citizen, SettlementUnlockState, WorkCategory,
};
use crate::gameplay::testing::perturbation::{
    GameplayPerturbationHarness, InventoryPerturbation, PerturbationNavigationBlocker,
};
use crate::gameplay::testing::resource_snapshots::snapshot_resource_amount;
use crate::gameplay::testing::scenarios::bootstrap::scenario_settlements;
use crate::gameplay::world::bootstrap::{
    ConstructionSiteSpec, NO_CONSTRUCTION_SITES_CONDITION_ID, NoConstructionSitesConditionPayload,
    QUEUE_SITES_ACTION_ID, RAISE_RESOURCE_TARGET_MINIMUMS_ACTION_ID,
    RaiseResourceTargetMinimumsActionPayload, ScenarioProgressionConditionScope,
    ScenarioProgressionPolicy, ScenarioSettlementControlKind, scenario_definition_by_id,
    scenario_ids,
};
use crate::gameplay::world::{
    GameTime, GameTimeDuration, GridPosition, NavigationBlocker, NavigationGrid, TerrainCell,
    WorldMap,
};
use crate::prelude::*;
use serde::Deserialize;

const GUIDED_FOLLOW_UP_STORAGE_HUT_ANCHOR: GridPosition = GridPosition::new(14, 10);
const SANDBOX_FOLLOW_UP_STORAGE_HUT_ANCHOR: GridPosition = GridPosition::new(30, 14);

#[derive(Debug, Deserialize)]
struct ContractGridPosition {
    x: i32,
    y: i32,
}

#[derive(Debug, Deserialize)]
struct ContractConstructionSitePayload {
    target: String,
    position: ContractGridPosition,
    state: ContractConstructionState,
}

#[derive(Debug, Deserialize)]
struct ContractQueueSitesPayload {
    sites: Vec<ContractConstructionSitePayload>,
}

#[derive(Debug, Deserialize)]
enum ContractConstructionState {
    Planned,
    Supplied,
    UnderConstruction,
    Completed,
}

const GUIDED_OPEN_JOB_MINIMA: &[(JobKind, usize)] =
    &[(JobKind::Harvest, 4), (JobKind::HaulToConstruction, 1)];
const SANDBOX_OPEN_JOB_MINIMA: &[(JobKind, usize)] = &[
    (JobKind::Harvest, 1),
    (JobKind::HaulToConstruction, 1),
    (JobKind::HaulToWorkstationInput, 1),
];

fn assert_shared_bootstrap_contracts(
    scenario_id: &str,
    follow_up_anchor: GridPosition,
    open_job_minima: &'static [(JobKind, usize)],
) {
    let mut app = bootstrapped_scenario_app(scenario_id);
    assert_shared_scenario_bootstrap_contracts(
        app.world_mut(),
        scenario_id,
        ScenarioBootstrapContractExpectations {
            open_job_minima,
            follow_up_building: crate::gameplay::world::tests::support::building_kind(
                "storage_hut",
            ),
            follow_up_anchor,
        },
    );
}

fn walkable_empty_cells(world: &mut World) -> Vec<GridPosition> {
    let occupied = world
        .query::<&GridPosition>()
        .iter(world)
        .copied()
        .collect::<HashSet<_>>();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();
    let dimensions = navigation.dimensions();
    let mut candidates = Vec::new();
    for y in 0..dimensions.y as i32 {
        for x in 0..dimensions.x as i32 {
            let position = GridPosition::new(x, y);
            if navigation.is_walkable(position) && !occupied.contains(&position) {
                candidates.push(position);
            }
        }
    }
    candidates
}

fn first_player_citizen(world: &mut World, settlement: Entity) -> Entity {
    world
        .query_filtered::<(Entity, &BelongsToSettlement), With<Citizen>>()
        .iter(world)
        .find_map(|(entity, belongs_to)| (belongs_to.settlement() == settlement).then_some(entity))
        .expect("bootstrapped scenario should expose at least one player citizen")
}

#[test]
fn guided_opening_shared_bootstrap_contracts_hold() {
    assert_shared_bootstrap_contracts(
        scenario_ids::GUIDED_OPENING,
        GUIDED_FOLLOW_UP_STORAGE_HUT_ANCHOR,
        GUIDED_OPEN_JOB_MINIMA,
    );
}

#[test]
fn sandbox_shared_bootstrap_contracts_hold() {
    assert_shared_bootstrap_contracts(
        scenario_ids::SANDBOX,
        SANDBOX_FOLLOW_UP_STORAGE_HUT_ANCHOR,
        SANDBOX_OPEN_JOB_MINIMA,
    );
}

#[test]
fn sandbox_starts_with_full_shelter_lane_available() {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    let settlement = scenario_settlements(app.world_mut()).player;
    let world = app.world();
    let construction_catalog = world.resource::<ConstructionCatalog>();
    let unlocks = world
        .get::<SettlementUnlockState>(settlement)
        .expect("sandbox player settlement should expose unlock state");

    assert!(unlocks.is_unlocked(BASIC_SHELTER));
    assert!(unlocks.is_unlocked(DURABLE_SHELTER));
    assert!(unlocks.is_unlocked(CULTIVATION));
    assert!(is_building_content_unlocked_for_settlement(
        construction_catalog,
        unlocks,
        &crate::gameplay::world::tests::support::building_kind("tent"),
    ));
    assert!(is_building_content_unlocked_for_settlement(
        construction_catalog,
        unlocks,
        &crate::gameplay::world::tests::support::building_kind("hut"),
    ));
}

#[test]
fn guided_opening_progression_contracts_are_explicitly_empty() {
    let definition = scenario_definition_by_id(scenario_ids::GUIDED_OPENING);
    let player = definition.settlement_by_control(ScenarioSettlementControlKind::PlayerControlled);
    let outpost = definition.settlement_by_control(ScenarioSettlementControlKind::AiControlled);

    assert!(
        player.progression_stages.is_empty(),
        "guided opening should keep player progression empty until we author it explicitly"
    );
    assert!(
        outpost.progression_stages.is_empty(),
        "guided opening should keep the AI outpost progression empty until we author it explicitly"
    );
}

#[test]
fn sandbox_progression_contracts_preserve_second_wave_story() {
    let definition = scenario_definition_by_id(scenario_ids::SANDBOX);
    let player = definition.settlement_by_control(ScenarioSettlementControlKind::PlayerControlled);
    let outpost = definition.settlement_by_control(ScenarioSettlementControlKind::AiControlled);

    assert_eq!(
        player.progression_stages.len(),
        1,
        "sandbox should keep a single authored progression stage for the player settlement"
    );
    assert!(
        outpost.progression_stages.is_empty(),
        "sandbox's AI outpost should not gain hidden progression stages"
    );

    let stage = &player.progression_stages[0];
    assert_eq!(stage.id, "second_wave");
    assert_eq!(stage.policy, ScenarioProgressionPolicy::Once);
    assert_eq!(stage.conditions.len(), 1);
    assert_eq!(stage.conditions[0].id(), NO_CONSTRUCTION_SITES_CONDITION_ID);
    assert_eq!(
        stage.conditions[0]
            .decode_payload::<NoConstructionSitesConditionPayload>()
            .unwrap(),
        NoConstructionSitesConditionPayload {
            scope: ScenarioProgressionConditionScope::Settlement,
        }
    );
    assert_eq!(stage.actions.len(), 2);
    assert_eq!(stage.actions[0].id(), QUEUE_SITES_ACTION_ID);
    let queued_sites = stage.actions[0]
        .decode_payload::<ContractQueueSitesPayload>()
        .unwrap()
        .sites;
    assert_eq!(
        queued_sites
            .iter()
            .map(|site| ConstructionSiteSpec::new(
                Box::leak(site.target.clone().into_boxed_str()),
                GridPosition::new(site.position.x, site.position.y),
                match site.state {
                    ContractConstructionState::Planned => {
                        crate::gameplay::construction::prelude::ConstructionState::Planned
                    }
                    ContractConstructionState::Supplied => {
                        crate::gameplay::construction::prelude::ConstructionState::Supplied
                    }
                    ContractConstructionState::UnderConstruction => {
                        crate::gameplay::construction::prelude::ConstructionState::UnderConstruction
                    }
                    ContractConstructionState::Completed => {
                        crate::gameplay::construction::prelude::ConstructionState::Completed
                    }
                },
            ))
            .collect::<Vec<_>>(),
        vec![
            ConstructionSiteSpec::new(
                "storage_hut",
                SANDBOX_FOLLOW_UP_STORAGE_HUT_ANCHOR,
                crate::gameplay::construction::prelude::ConstructionState::Planned,
            ),
            ConstructionSiteSpec::new(
                "hut",
                GridPosition::new(26, 24),
                crate::gameplay::construction::prelude::ConstructionState::Planned,
            ),
            ConstructionSiteSpec::new(
                "crafters_hut",
                GridPosition::new(15, 20),
                crate::gameplay::construction::prelude::ConstructionState::Planned,
            ),
            ConstructionSiteSpec::new(
                "campfire",
                GridPosition::new(31, 19),
                crate::gameplay::construction::prelude::ConstructionState::Planned,
            ),
        ]
    );
    assert_eq!(
        stage.actions[1].id(),
        RAISE_RESOURCE_TARGET_MINIMUMS_ACTION_ID
    );
    assert_eq!(
        stage.actions[1]
            .decode_payload::<RaiseResourceTargetMinimumsActionPayload>()
            .unwrap()
            .targets
            .into_iter()
            .map(|target| (target.resource, target.amount))
            .collect::<Vec<_>>(),
        vec![
            ("sticks".to_string(), 176),
            ("stone".to_string(), 96),
            ("wooden_harpoon".to_string(), 4),
            ("primitive_knife".to_string(), 4),
            ("wooden_spear".to_string(), 4),
        ]
    );
}

#[test]
fn shared_perturbation_harness_applies_queued_world_and_settlement_mutations() {
    let mut harness = GameplayPerturbationHarness::sandbox();
    let player = harness.player_settlement();
    let citizen = first_player_citizen(harness.world_mut(), player);
    let initial_time = *harness.world().resource::<GameTime>();
    let expected_season = initial_time.season().next();

    let mut empty_cells = walkable_empty_cells(harness.world_mut())
        .into_iter()
        .filter(|position| *position != SANDBOX_FOLLOW_UP_STORAGE_HUT_ANCHOR);
    let navigation_cell = empty_cells
        .next()
        .expect("sandbox should expose at least one open cell for perturbation");
    let storage_position = empty_cells
        .next()
        .expect("sandbox should expose a second open cell for public storage perturbation");

    harness
        .queue_navigation_cells(
            PerturbationNavigationBlocker::Building,
            true,
            [navigation_cell],
        )
        .queue_player_public_storage(storage_position, 24)
        .queue_player_construction_site(
            crate::gameplay::world::tests::support::building_kind("storage_hut"),
            SANDBOX_FOLLOW_UP_STORAGE_HUT_ANCHOR,
        )
        .queue_player_resource_target(test_id("sticks"), 88)
        .queue_player_labor_priority(WorkCategory::Construction, 7)
        .queue_player_unlock(PRIMITIVE_CRAFTING, true)
        .queue_advance_game_time(GameTimeDuration::from_days(31))
        .queue_inventory_edit(
            citizen,
            test_id("sticks"),
            InventoryPerturbation::AddStable(3),
        )
        .run_update();

    let snapshot = harness.assert_player_read_model_consistent();

    assert_eq!(snapshot.season.current(), expected_season);
    assert!(snapshot.game_time > initial_time);
    assert!(
        snapshot.construction_sites.iter().any(|site| {
            site.target == crate::gameplay::world::tests::support::building_kind("storage_hut")
                && site.position == SANDBOX_FOLLOW_UP_STORAGE_HUT_ANCHOR
        }),
        "shared perturbation harness should queue a runtime construction site: {snapshot:?}"
    );
    assert!(
        snapshot.storages.iter().any(|storage| {
            storage.position == Some(storage_position) && storage.access == StorageAccess::Public
        }),
        "shared perturbation harness should spawn a public storage entity: {snapshot:?}"
    );
    assert!(
        snapshot
            .resource_targets
            .iter()
            .any(|(resource, target)| *resource == test_id("sticks") && *target == 88),
        "shared perturbation harness should edit player resource targets: {snapshot:?}"
    );
    assert!(
        snapshot
            .labor_priorities
            .iter()
            .any(|(category, priority)| *category == WorkCategory::Construction && *priority == 7),
        "shared perturbation harness should edit player labor priorities: {snapshot:?}"
    );
    assert!(
        snapshot.unlocks.contains(&Unlock::from(PRIMITIVE_CRAFTING)),
        "shared perturbation harness should toggle player unlocks: {snapshot:?}"
    );
    assert!(
        snapshot.workers.iter().any(|worker| {
            worker.entity == citizen
                && snapshot_resource_amount(&worker.carried_resources, test_id("sticks")) == 3
        }),
        "shared perturbation harness should edit actor inventory: {snapshot:?}"
    );
    assert!(
        snapshot
            .trace
            .iter()
            .any(|entry| entry.contains("AddPlayerConstructionSite")),
        "trace should record queued mutation diagnostics: {snapshot:?}"
    );

    let navigation = {
        let world = harness.world_mut();
        world
            .query_filtered::<&NavigationGrid, With<WorldMap>>()
            .single(world)
            .unwrap()
            .clone()
    };
    assert_eq!(
        navigation.get(navigation_cell),
        Some(TerrainCell::Blocked(NavigationBlocker::Building))
    );

    harness
        .queue_navigation_cells(
            PerturbationNavigationBlocker::Building,
            false,
            [navigation_cell],
        )
        .apply_pending()
        .queue_despawn(citizen)
        .apply_pending();

    let navigation = {
        let world = harness.world_mut();
        world
            .query_filtered::<&NavigationGrid, With<WorldMap>>()
            .single(world)
            .unwrap()
            .clone()
    };
    assert_eq!(navigation.get(navigation_cell), Some(TerrainCell::Walkable));
    assert!(harness.world().get_entity(citizen).is_err());
}
