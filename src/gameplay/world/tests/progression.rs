use ron::value::RawValue;

use super::support::bootstrap::bootstrapped_scenario_app;
use super::support::progression::{
    ProgressionTrace, assert_active_repeatable_stages, assert_completed_once_stages,
};
use super::support::runtime::run_fixed_step_with_runtime_invariants;
use crate::gameplay::construction::prelude::ConstructionTarget;
use crate::gameplay::economy::test_support::test_id;
use crate::gameplay::settlement::{
    BelongsToSettlement, ConstructionSite, SettlementId, SettlementResourceTargets,
};
use crate::gameplay::testing::runtime::{TestAppBuilder, run_fixed_steps};
use crate::gameplay::testing::scenarios::bootstrap::scenario_settlements;
use crate::gameplay::world::bootstrap::{
    NO_CONSTRUCTION_SITES_CONDITION_ID, NoConstructionSitesConditionPayload,
    RAISE_RESOURCE_TARGET_MINIMUMS_ACTION_ID, ScenarioDefinition, ScenarioProgressionAction,
    ScenarioProgressionCondition, ScenarioProgressionConditionScope, ScenarioProgressionPlugin,
    ScenarioProgressionPolicy, ScenarioProgressionStage, ScenarioRegistry,
    ScenarioSettlementControlKind, ScenarioSettlementDefinition, ScenarioStorageAnchorSpec,
    SelectedStartVariant, leak_progression_payload, scenario_definition_by_id, scenario_ids,
};
use crate::gameplay::world::{GridPosition, GridRect, MapDimensions, Season, SettlementSpawnSlot};
use crate::prelude::*;

const SANDBOX_SECOND_WAVE_ID: &str = "second_wave";
const REPEATABLE_PROGRESS_SCENARIO_ID: &str = "repeatable_progression";
const REPEATABLE_PROGRESS_SETTLEMENT_ID: SettlementId = SettlementId::new(9001);
const REPEATABLE_STAGE_ID: &str = "repeatable_supply";

fn repeatable_storage_anchors() -> Arc<[ScenarioStorageAnchorSpec]> {
    Arc::from([ScenarioStorageAnchorSpec::starter_stash(
        GridPosition::new(1, 1),
        Arc::from([("sticks", 1u32)]),
    )])
}

fn progression_payload(raw: &str) -> &'static RawValue {
    leak_progression_payload(
        RawValue::from_boxed_ron(raw.to_string().into_boxed_str())
            .expect("test progression payload should parse as RON"),
    )
}

fn repeatable_stage_conditions() -> Arc<[ScenarioProgressionCondition]> {
    Arc::from([ScenarioProgressionCondition::new(
        NO_CONSTRUCTION_SITES_CONDITION_ID,
        progression_payload("(scope: Settlement)"),
    )])
}

fn repeatable_stage_actions() -> Arc<[ScenarioProgressionAction]> {
    Arc::from([ScenarioProgressionAction::new(
        RAISE_RESOURCE_TARGET_MINIMUMS_ACTION_ID,
        progression_payload(
            r#"(targets: [
                    (resource: "sticks", amount: 5),
                ])"#,
        ),
    )])
}

fn repeatable_progression_scenario_definition() -> &'static ScenarioDefinition {
    Box::leak(Box::new(ScenarioDefinition {
        map_name: "Repeatable Progression Test Map",
        starting_season: Season::Spring,
        dimensions: MapDimensions::new(4, 4, 1),
        starter_clearing_area: GridRect::new(0, 0, 4, 4),
        world_regions: Arc::from([]),
        region_connections: Arc::from([]),
        world_points_of_interest: Arc::from([]),
        settlement_candidates: Arc::from([]),
        world_tags: Arc::from([]),
        terrain_features: Arc::from([]),
        spawn_regions: Arc::from([]),
        resource_nodes: Arc::from([]),
        wildlife_spawns: Arc::from([]),
        settlements: Arc::from([ScenarioSettlementDefinition {
            id: REPEATABLE_PROGRESS_SETTLEMENT_ID,
            settlement_name: "Repeatable Progression Settlement",
            control: ScenarioSettlementControlKind::PlayerControlled,
            position: GridPosition::new(1, 1),
            spawn_slot: SettlementSpawnSlot(0),
            households: Arc::from([]),
            buildings: Arc::from([]),
            sites: Arc::from([]),
            storage_anchors: repeatable_storage_anchors(),
            resource_targets: Arc::from([]),
            unlocks: Arc::from([]),
            needs: None,
            labor_priorities: Arc::from([]),
            workstation_buffer_seeds: Arc::from([]),
            progression_stages: Arc::from([ScenarioProgressionStage {
                id: REPEATABLE_STAGE_ID,
                policy: ScenarioProgressionPolicy::Repeatable,
                conditions: repeatable_stage_conditions(),
                actions: repeatable_stage_actions(),
            }]),
        }]),
    }))
}

#[test]
fn sandbox_second_wave_executes_once_after_player_sites_clear() {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    let settlement = scenario_settlements(app.world_mut()).player;

    clear_settlement_construction_sites(app.world_mut(), settlement);

    let mut trace = ProgressionTrace::default();
    let before = trace.capture(app.world_mut(), settlement, "before second wave");
    assert_completed_once_stages(&before.snapshot, &[]);
    assert_active_repeatable_stages(&before.snapshot, &[]);

    run_fixed_step_with_runtime_invariants(&mut app);

    let first_activation = trace.capture(app.world_mut(), settlement, "after second wave");
    assert_completed_once_stages(&first_activation.snapshot, &[SANDBOX_SECOND_WAVE_ID]);
    assert_active_repeatable_stages(&first_activation.snapshot, &[]);
    assert_eq!(
        first_activation.newly_completed_once,
        vec![SANDBOX_SECOND_WAVE_ID]
    );
    assert_eq!(first_activation.newly_queued_sites.len(), 4);
    assert_eq!(first_activation.raised_resource_targets.len(), 5);

    {
        let mut resource_targets = app
            .world_mut()
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("sandbox player settlement should expose resource targets");
        resource_targets.set(test_id("sticks"), 0);
    }
    clear_settlement_construction_sites(app.world_mut(), settlement);

    let cleared = trace.capture(app.world_mut(), settlement, "cleared second wave sites");
    assert_completed_once_stages(&cleared.snapshot, &[SANDBOX_SECOND_WAVE_ID]);

    run_fixed_step_with_runtime_invariants(&mut app);

    let second_activation = trace.capture(app.world_mut(), settlement, "after second chance");
    assert_completed_once_stages(&second_activation.snapshot, &[SANDBOX_SECOND_WAVE_ID]);
    assert!(second_activation.newly_completed_once.is_empty());
    assert!(second_activation.newly_queued_sites.is_empty());
    assert!(second_activation.raised_resource_targets.is_empty());
    assert_eq!(
        resource_target_amount(app.world(), settlement, test_id("sticks")),
        Some(0)
    );
}

#[test]
fn sandbox_second_wave_uses_settlement_scoped_conditions() {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    let settlements = scenario_settlements(app.world_mut());
    let player = settlements.player;
    let outpost = settlements.outpost;

    assert!(
        definition_player_stage(scenario_ids::SANDBOX).conditions[0]
            .decode_payload::<NoConstructionSitesConditionPayload>()
            .unwrap()
            == NoConstructionSitesConditionPayload {
                scope: ScenarioProgressionConditionScope::Settlement,
            },
        "sandbox progression coverage expects a settlement-scoped second wave stage"
    );

    clear_settlement_construction_sites(app.world_mut(), player);
    spawn_synthetic_construction_site(app.world_mut(), outpost);

    let mut trace = ProgressionTrace::default();
    let before = trace.capture(app.world_mut(), player, "before scoped activation");
    assert_completed_once_stages(&before.snapshot, &[]);

    run_fixed_step_with_runtime_invariants(&mut app);

    let after = trace.capture(app.world_mut(), player, "after scoped activation");
    assert_eq!(after.newly_completed_once, vec![SANDBOX_SECOND_WAVE_ID]);
    assert_eq!(after.newly_queued_sites.len(), 4);
}

#[test]
fn repeatable_progression_stage_rearms_after_conditions_clear_and_return() {
    let (mut app, settlement) = repeatable_progression_app();
    let mut trace = ProgressionTrace::default();

    let before = trace.capture(app.world_mut(), settlement, "baseline");
    assert_completed_once_stages(&before.snapshot, &[]);
    assert_active_repeatable_stages(&before.snapshot, &[]);
    assert_eq!(
        resource_target_amount(app.world(), settlement, test_id("sticks")),
        Some(0)
    );

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let first_activation = trace.capture(app.world_mut(), settlement, "first activation");
    assert_completed_once_stages(&first_activation.snapshot, &[]);
    assert_active_repeatable_stages(&first_activation.snapshot, &[REPEATABLE_STAGE_ID]);
    assert_eq!(
        first_activation.newly_activated_repeatable,
        vec![REPEATABLE_STAGE_ID]
    );
    assert_eq!(first_activation.raised_resource_targets.len(), 1);
    assert_eq!(
        resource_target_amount(app.world(), settlement, test_id("sticks")),
        Some(5)
    );

    {
        let mut resource_targets = app
            .world_mut()
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("repeatable settlement should expose resource targets");
        resource_targets.set(test_id("sticks"), 0);
    }
    spawn_synthetic_construction_site(app.world_mut(), settlement);
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let deactivated = trace.capture(app.world_mut(), settlement, "deactivated");
    assert_completed_once_stages(&deactivated.snapshot, &[]);
    assert_active_repeatable_stages(&deactivated.snapshot, &[]);
    assert_eq!(
        deactivated.newly_deactivated_repeatable,
        vec![REPEATABLE_STAGE_ID]
    );
    assert!(deactivated.raised_resource_targets.is_empty());
    assert_eq!(
        resource_target_amount(app.world(), settlement, test_id("sticks")),
        Some(0)
    );

    clear_settlement_construction_sites(app.world_mut(), settlement);
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let second_activation = trace.capture(app.world_mut(), settlement, "second activation");
    assert_completed_once_stages(&second_activation.snapshot, &[]);
    assert_active_repeatable_stages(&second_activation.snapshot, &[REPEATABLE_STAGE_ID]);
    assert_eq!(
        second_activation.newly_activated_repeatable,
        vec![REPEATABLE_STAGE_ID]
    );
    assert_eq!(second_activation.raised_resource_targets.len(), 1);
    assert_eq!(
        resource_target_amount(app.world(), settlement, test_id("sticks")),
        Some(5)
    );
}

fn definition_player_stage(
    scenario_id: &str,
) -> &'static crate::gameplay::world::bootstrap::ScenarioProgressionStage {
    let definition = scenario_definition_by_id(scenario_id);
    definition
        .settlement_by_control(ScenarioSettlementControlKind::PlayerControlled)
        .progression_stages
        .first()
        .expect("scenario should expose a player progression stage")
}

fn repeatable_progression_app() -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(
        ScenarioRegistry::from_test_definitions(&[(
            REPEATABLE_PROGRESS_SCENARIO_ID,
            "Repeatable Progression",
            "Synthetic repeatable progression test scenario",
            repeatable_progression_scenario_definition(),
        )])
        .expect("repeatable progression test registry should load"),
    );
    app.insert_resource(SelectedStartVariant::authored_scenario(
        REPEATABLE_PROGRESS_SCENARIO_ID,
    ));
    app.insert_resource(crate::gameplay::construction::test_construction_catalog());
    app.add_plugins(ScenarioProgressionPlugin);

    let settlement = app
        .world_mut()
        .spawn((
            REPEATABLE_PROGRESS_SETTLEMENT_ID,
            SettlementResourceTargets::dormant_outpost(&crate::prelude::test_resource_catalog()),
            crate::gameplay::world::bootstrap::ScenarioProgressionState::default(),
        ))
        .id();

    (app, settlement)
}

fn clear_settlement_construction_sites(world: &mut World, settlement: Entity) {
    let entities = world
        .query_filtered::<(Entity, &BelongsToSettlement), With<ConstructionSite>>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(entity)
        })
        .collect::<Vec<_>>();

    for entity in entities {
        assert!(
            world.despawn(entity),
            "progression tests should be able to clear settlement construction sites"
        );
    }
}

fn spawn_synthetic_construction_site(world: &mut World, settlement: Entity) {
    world.spawn((
        ConstructionSite,
        BelongsToSettlement(settlement),
        ConstructionTarget(crate::gameplay::world::tests::support::building_content_id(
            "storage_hut",
        )),
    ));
}

fn resource_target_amount(
    world: &World,
    settlement: Entity,
    resource: crate::gameplay::economy::ResourceId,
) -> Option<u32> {
    world
        .get::<SettlementResourceTargets>(settlement)
        .and_then(|targets| targets.get(resource))
}
