use super::super::loaded::{LoadedScenarioProgressionAction, LoadedScenarioProgressionStage};
use super::super::progression::{
    ScenarioProgressionConditionState, execute_progression_action as dispatch_progression_action,
    progression_condition_matches, project_progression_action_condition_state,
};
use super::super::registry::{ScenarioRegistry, SelectedStartVariant};
use super::super::spec::ScenarioProgressionPolicy;

use crate::gameplay::settlement;
use crate::prelude::*;

pub struct ScenarioProgressionPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScenarioProgressionSet {
    Runtime,
}

impl Plugin for ScenarioProgressionPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ScenarioProgressionActionRequest>()
            .configure_sets(
                FixedUpdate,
                ScenarioProgressionSet::Runtime
                    .after(settlement::SettlementGrowthRuntimeRequestSet::AfterPartnerFormation)
                    .in_set(GameplaySimulationSet::Settlement),
            )
            .add_systems(
                FixedUpdate,
                (
                    advance_scenario_progression,
                    apply_scenario_progression_actions,
                )
                    .chain()
                    .run_if(selected_start_variant_is_authored_scenario)
                    .in_set(ScenarioProgressionSet::Runtime),
            );
    }
}

fn selected_start_variant_is_authored_scenario(
    selected_variant: Option<Res<SelectedStartVariant>>,
) -> bool {
    selected_start_variant_is_authored_scenario_value(selected_variant.as_deref())
}

fn selected_start_variant_is_authored_scenario_value(
    selected_variant: Option<&SelectedStartVariant>,
) -> bool {
    selected_variant
        .and_then(SelectedStartVariant::as_authored_scenario_id)
        .is_some()
}

#[derive(Component, Debug, Default, Clone, PartialEq, Eq)]
pub struct ScenarioProgressionState {
    completed_once: BTreeSet<&'static str>,
    active_repeatable: BTreeSet<&'static str>,
}

#[derive(Message, Debug, Clone)]
struct ScenarioProgressionActionRequest {
    settlement: Entity,
    stage_id: &'static str,
    action: LoadedScenarioProgressionAction,
}

#[derive(SystemParam)]
struct ScenarioProgressionConditionQueries<'w, 's> {
    construction_sites:
        Query<'w, 's, &'static settlement::BelongsToSettlement, With<settlement::ConstructionSite>>,
}

impl ScenarioProgressionConditionQueries<'_, '_> {
    fn snapshot(&self) -> ScenarioProgressionConditionState {
        let mut settlements_with_construction_sites = HashSet::new();
        for belongs_to in self.construction_sites.iter() {
            settlements_with_construction_sites.insert(belongs_to.settlement());
        }

        ScenarioProgressionConditionState::with_construction_sites(
            !settlements_with_construction_sites.is_empty(),
            settlements_with_construction_sites,
        )
    }
}

fn advance_scenario_progression(
    selected_variant: Res<SelectedStartVariant>,
    scenario_registry: Res<ScenarioRegistry>,
    progression_conditions: ScenarioProgressionConditionQueries,
    mut progression_settlements: Query<(
        Entity,
        &settlement::SettlementId,
        &mut ScenarioProgressionState,
    )>,
    mut action_requests: MessageWriter<ScenarioProgressionActionRequest>,
) {
    let Some(selected_scenario) = selected_variant.as_authored_scenario_id() else {
        return;
    };
    let loaded_manifest =
        match super::selected_loaded_manifest(&scenario_registry, selected_scenario.as_str()) {
            Ok(loaded_manifest) => loaded_manifest,
            Err(error) => {
                super::log_bootstrap_runtime_error("advance scenario progression", &error);
                return;
            }
        };
    let mut condition_state = progression_conditions.snapshot();

    for (settlement, settlement_id, mut progression_state) in &mut progression_settlements {
        let authored_settlement = loaded_manifest.settlement_by_id(*settlement_id);
        for stage in authored_settlement.progression_stages.iter() {
            let conditions_met = stage.conditions.iter().all(|condition| {
                progression_condition_matches(settlement, &condition_state, condition)
            });
            let should_execute =
                progression_stage_should_execute(&progression_state, stage, conditions_met);
            if should_execute {
                for request in
                    progression_action_requests_for_stage(settlement, stage, &mut condition_state)
                {
                    action_requests.write(request);
                }
            }
            progression_state.record_evaluation(stage, conditions_met, should_execute);
        }
    }
}

fn progression_stage_should_execute(
    state: &ScenarioProgressionState,
    stage: &LoadedScenarioProgressionStage,
    conditions_met: bool,
) -> bool {
    match stage.policy {
        ScenarioProgressionPolicy::Once => {
            conditions_met && !state.completed_once.contains(stage.id)
        }
        ScenarioProgressionPolicy::Repeatable => {
            conditions_met && !state.active_repeatable.contains(stage.id)
        }
    }
}

fn progression_action_requests_for_stage(
    settlement: Entity,
    stage: &LoadedScenarioProgressionStage,
    condition_state: &mut ScenarioProgressionConditionState,
) -> Vec<ScenarioProgressionActionRequest> {
    stage
        .actions
        .iter()
        .cloned()
        .map(|action| {
            project_progression_action_condition_state(settlement, &action, condition_state);
            ScenarioProgressionActionRequest {
                settlement,
                stage_id: stage.id,
                action,
            }
        })
        .collect()
}

fn apply_scenario_progression_actions(
    mut action_requests: MessageReader<ScenarioProgressionActionRequest>,
    mut placement: crate::gameplay::construction::placement::RuntimeBuildingPlacementContext,
    mut resource_targets: Query<&mut settlement::SettlementResourceTargets>,
) {
    for request in action_requests.read() {
        dispatch_progression_action(
            request.settlement,
            request.stage_id,
            &request.action,
            &mut placement,
            &mut resource_targets,
        );
    }
}

impl ScenarioProgressionState {
    pub fn completed_once(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.completed_once.iter().copied()
    }

    pub fn active_repeatable(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.active_repeatable.iter().copied()
    }

    fn record_evaluation(
        &mut self,
        stage: &LoadedScenarioProgressionStage,
        conditions_met: bool,
        executed: bool,
    ) {
        match stage.policy {
            ScenarioProgressionPolicy::Once => {
                if executed {
                    self.completed_once.insert(stage.id);
                }
            }
            ScenarioProgressionPolicy::Repeatable => {
                if conditions_met {
                    self.active_repeatable.insert(stage.id);
                } else {
                    self.active_repeatable.remove(stage.id);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ron::value::RawValue;

    use super::super::super::loaded::LoadedScenarioProgressionCondition;
    use crate::gameplay::world::bootstrap::progression::{
        compile_progression_action, compile_progression_condition, leak_progression_payload,
    };
    use crate::gameplay::world::bootstrap::{
        NO_CONSTRUCTION_SITES_CONDITION_ID, QUEUE_SITES_ACTION_ID, ScenarioProgressionAction,
        ScenarioProgressionCondition, ScenarioProgressionConditionScope,
    };

    fn payload(raw: &str) -> &'static RawValue {
        leak_progression_payload(
            RawValue::from_boxed_ron(raw.to_string().into_boxed_str())
                .expect("test progression payload should be valid RON"),
        )
    }

    fn no_construction_sites_condition(
        scope: ScenarioProgressionConditionScope,
    ) -> ScenarioProgressionCondition {
        let raw = match scope {
            ScenarioProgressionConditionScope::Settlement => "(scope: Settlement)",
            ScenarioProgressionConditionScope::Scenario => "(scope: Scenario)",
        };
        ScenarioProgressionCondition::new(NO_CONSTRUCTION_SITES_CONDITION_ID, payload(raw))
    }

    fn queued_sites_action() -> LoadedScenarioProgressionAction {
        compile_progression_action(
            "test_scenario",
            "test_scenario",
            &ScenarioProgressionAction::new(
                QUEUE_SITES_ACTION_ID,
                payload(
                    r#"(sites: [
                        (
                            target: "storage_hut",
                            position: (x: 2, y: 3),
                            state: Planned,
                        ),
                    ])"#,
                ),
            ),
            &crate::prelude::test_resource_catalog(),
        )
        .expect("queue-sites test payload should compile")
    }

    fn test_stage(
        id: &'static str,
        policy: ScenarioProgressionPolicy,
    ) -> LoadedScenarioProgressionStage {
        LoadedScenarioProgressionStage {
            id,
            policy,
            conditions: Vec::<LoadedScenarioProgressionCondition>::new().into(),
            actions: Vec::<LoadedScenarioProgressionAction>::new().into(),
        }
    }

    fn test_stage_with_actions(
        id: &'static str,
        policy: ScenarioProgressionPolicy,
        actions: &[LoadedScenarioProgressionAction],
    ) -> LoadedScenarioProgressionStage {
        LoadedScenarioProgressionStage {
            id,
            policy,
            conditions: Vec::<LoadedScenarioProgressionCondition>::new().into(),
            actions: actions.to_vec().into(),
        }
    }

    #[test]
    fn once_progression_stage_executes_only_before_completion() {
        let stage = test_stage("once-stage", ScenarioProgressionPolicy::Once);
        let mut state = ScenarioProgressionState::default();

        assert!(progression_stage_should_execute(&state, &stage, true));
        state.record_evaluation(&stage, true, true);
        assert!(!progression_stage_should_execute(&state, &stage, true));
    }

    #[test]
    fn repeatable_progression_stage_executes_on_condition_edges() {
        let stage = test_stage("repeatable-stage", ScenarioProgressionPolicy::Repeatable);
        let mut state = ScenarioProgressionState::default();

        assert!(progression_stage_should_execute(&state, &stage, true));
        state.record_evaluation(&stage, true, true);
        assert!(!progression_stage_should_execute(&state, &stage, true));

        state.record_evaluation(&stage, false, false);
        assert!(progression_stage_should_execute(&state, &stage, true));
    }

    #[test]
    fn queued_sites_update_condition_snapshot_for_later_stage_evaluation() {
        let mut app = App::new();
        let settlement = app.world_mut().spawn_empty().id();
        let stage = test_stage_with_actions(
            "queue-sites",
            ScenarioProgressionPolicy::Once,
            &[queued_sites_action()],
        );
        let mut condition_state = ScenarioProgressionConditionState::default();

        let settlement_condition = compile_progression_condition(
            "test_scenario",
            "test_scenario",
            &no_construction_sites_condition(ScenarioProgressionConditionScope::Settlement),
        )
        .expect("settlement condition should compile");
        let scenario_condition = compile_progression_condition(
            "test_scenario",
            "test_scenario",
            &no_construction_sites_condition(ScenarioProgressionConditionScope::Scenario),
        )
        .expect("scenario condition should compile");

        assert!(progression_condition_matches(
            settlement,
            &condition_state,
            &settlement_condition
        ));

        let requests =
            progression_action_requests_for_stage(settlement, &stage, &mut condition_state);

        assert_eq!(requests.len(), 1);
        assert!(!progression_condition_matches(
            settlement,
            &condition_state,
            &settlement_condition
        ));
        assert!(!progression_condition_matches(
            settlement,
            &condition_state,
            &scenario_condition
        ));
    }

    #[test]
    fn authored_start_variants_enable_progression_runtime() {
        let mut app = App::new();
        app.insert_resource(SelectedStartVariant::authored_scenario("sandbox"));

        assert!(selected_start_variant_is_authored_scenario_value(
            app.world().get_resource::<SelectedStartVariant>(),
        ));
    }

    #[test]
    fn procedural_start_variants_disable_progression_runtime() {
        let mut app = App::new();
        app.insert_resource(SelectedStartVariant::procedural_preset(
            super::super::super::preset_ids::BOUNDED_V1,
            42,
        ));

        assert!(!selected_start_variant_is_authored_scenario_value(
            app.world().get_resource::<SelectedStartVariant>(),
        ));
    }
}
