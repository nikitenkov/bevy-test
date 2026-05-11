use ron::value::RawValue;
use serde::Deserialize;

use super::assets::ScenarioLoadError;
use super::loaded::{
    LoadedScenarioProgressionAction, LoadedScenarioProgressionCondition,
    LoadedScenarioResourceAmount,
};
use super::spec::{ConstructionSiteSpec, ScenarioProgressionAction, ScenarioProgressionCondition};
use crate::gameplay::construction::placement::{
    RuntimeBuildingPlacementContext, ScriptedBuildingPlacement, place_scripted_building_order,
};
use crate::gameplay::construction::prelude::ConstructionState;
use crate::gameplay::economy::ResourceCatalog;
use crate::gameplay::settlement;
use crate::gameplay::world::GridPosition;
use crate::prelude::*;

pub const NO_CONSTRUCTION_SITES_CONDITION_ID: &str = "no_construction_sites";
pub const QUEUE_SITES_ACTION_ID: &str = "queue_sites";
pub const RAISE_RESOURCE_TARGET_MINIMUMS_ACTION_ID: &str = "raise_resource_target_minimums";

pub fn default_progression_payload() -> Box<RawValue> {
    RawValue::from_boxed_ron("()".into())
        .expect("static empty scenario progression payload should be valid RON")
}

pub fn leak_progression_payload(payload: Box<RawValue>) -> &'static RawValue {
    Box::leak(payload)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum ScenarioProgressionConditionScope {
    Settlement,
    Scenario,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoConstructionSitesConditionPayload {
    pub scope: ScenarioProgressionConditionScope,
}

#[derive(Debug, Default, Clone)]
pub struct ScenarioProgressionConditionState {
    any_construction_sites: bool,
    settlements_with_construction_sites: HashSet<Entity>,
}

impl ScenarioProgressionConditionState {
    pub fn with_construction_sites(
        any_construction_sites: bool,
        settlements_with_construction_sites: HashSet<Entity>,
    ) -> Self {
        Self {
            any_construction_sites,
            settlements_with_construction_sites,
        }
    }

    pub fn construction_sites_exist(
        &self,
        settlement: Entity,
        scope: ScenarioProgressionConditionScope,
    ) -> bool {
        match scope {
            ScenarioProgressionConditionScope::Settlement => self
                .settlements_with_construction_sites
                .contains(&settlement),
            ScenarioProgressionConditionScope::Scenario => self.any_construction_sites,
        }
    }

    pub fn mark_construction_sites_queued(&mut self, settlement: Entity) {
        self.any_construction_sites = true;
        self.settlements_with_construction_sites.insert(settlement);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct QueueSitesActionPayload {
    sites: Vec<AuthoredConstructionSiteSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct AuthoredConstructionSiteSpec {
    target: String,
    position: AuthoredGridPosition,
    state: AuthoredConstructionState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct AuthoredGridPosition {
    x: i32,
    y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
enum AuthoredConstructionState {
    Planned,
    Supplied,
    UnderConstruction,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RaiseResourceTargetMinimumsActionPayload {
    pub targets: Vec<AuthoredProgressionResourceAmount>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthoredProgressionResourceAmount {
    pub resource: String,
    pub amount: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CompiledQueueSitesActionPayload {
    sites: &'static [ConstructionSiteSpec],
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CompiledRaiseResourceTargetMinimumsActionPayload {
    targets: Box<[LoadedScenarioResourceAmount]>,
}

trait ScenarioProgressionConditionHandler: Send + Sync {
    fn id(&self) -> &'static str;

    fn compile(
        &self,
        scenario_id: &str,
        scenario_path: &str,
        condition: &ScenarioProgressionCondition,
    ) -> Result<LoadedScenarioProgressionCondition, ScenarioLoadError>;

    fn matches(
        &self,
        settlement: Entity,
        state: &ScenarioProgressionConditionState,
        condition: &LoadedScenarioProgressionCondition,
    ) -> bool;
}

trait ScenarioProgressionActionHandler: Send + Sync {
    fn id(&self) -> &'static str;

    fn compile(
        &self,
        scenario_id: &str,
        scenario_path: &str,
        action: &ScenarioProgressionAction,
        resource_catalog: &ResourceCatalog,
    ) -> Result<LoadedScenarioProgressionAction, ScenarioLoadError>;

    fn project_condition_state(
        &self,
        settlement: Entity,
        action: &LoadedScenarioProgressionAction,
        state: &mut ScenarioProgressionConditionState,
    );

    fn execute(
        &self,
        settlement: Entity,
        stage_id: &str,
        action: &LoadedScenarioProgressionAction,
        placement: &mut RuntimeBuildingPlacementContext,
        resource_targets: &mut Query<&mut settlement::SettlementResourceTargets>,
    );
}

struct ScenarioProgressionConditionRegistry {
    handlers: HashMap<&'static str, Box<dyn ScenarioProgressionConditionHandler>>,
}

impl ScenarioProgressionConditionRegistry {
    fn shared() -> &'static Self {
        static REGISTRY: OnceLock<ScenarioProgressionConditionRegistry> = OnceLock::new();
        REGISTRY.get_or_init(|| {
            let mut handlers =
                HashMap::<&'static str, Box<dyn ScenarioProgressionConditionHandler>>::new();
            let handler = Box::new(NoConstructionSitesConditionHandler);
            handlers.insert(handler.id(), handler);
            Self { handlers }
        })
    }

    fn compile(
        &self,
        scenario_id: &str,
        scenario_path: &str,
        condition: &ScenarioProgressionCondition,
    ) -> Result<LoadedScenarioProgressionCondition, ScenarioLoadError> {
        let Some(handler) = self.handlers.get(condition.id()) else {
            return Err(invalid_progression_definition(
                scenario_id,
                scenario_path,
                format!("unknown progression condition `{}`", condition.id()),
            ));
        };
        handler.compile(scenario_id, scenario_path, condition)
    }

    fn matches(
        &self,
        settlement: Entity,
        state: &ScenarioProgressionConditionState,
        condition: &LoadedScenarioProgressionCondition,
    ) -> bool {
        let Some(handler) = self.handlers.get(condition.id()) else {
            panic!(
                "missing scenario progression condition handler `{}` for compiled stage",
                condition.id()
            );
        };
        handler.matches(settlement, state, condition)
    }
}

struct ScenarioProgressionActionRegistry {
    handlers: HashMap<&'static str, Box<dyn ScenarioProgressionActionHandler>>,
}

impl ScenarioProgressionActionRegistry {
    fn shared() -> &'static Self {
        static REGISTRY: OnceLock<ScenarioProgressionActionRegistry> = OnceLock::new();
        REGISTRY.get_or_init(|| {
            let mut handlers =
                HashMap::<&'static str, Box<dyn ScenarioProgressionActionHandler>>::new();
            for handler in [
                Box::new(QueueSitesActionHandler) as Box<dyn ScenarioProgressionActionHandler>,
                Box::new(RaiseResourceTargetMinimumsActionHandler),
            ] {
                handlers.insert(handler.id(), handler);
            }
            Self { handlers }
        })
    }

    fn compile(
        &self,
        scenario_id: &str,
        scenario_path: &str,
        action: &ScenarioProgressionAction,
        resource_catalog: &ResourceCatalog,
    ) -> Result<LoadedScenarioProgressionAction, ScenarioLoadError> {
        let Some(handler) = self.handlers.get(action.id()) else {
            return Err(invalid_progression_definition(
                scenario_id,
                scenario_path,
                format!("unknown progression action `{}`", action.id()),
            ));
        };
        handler.compile(scenario_id, scenario_path, action, resource_catalog)
    }

    fn project_condition_state(
        &self,
        settlement: Entity,
        action: &LoadedScenarioProgressionAction,
        state: &mut ScenarioProgressionConditionState,
    ) {
        let Some(handler) = self.handlers.get(action.id()) else {
            panic!(
                "missing scenario progression action handler `{}` for compiled stage",
                action.id()
            );
        };
        handler.project_condition_state(settlement, action, state);
    }

    fn execute(
        &self,
        settlement: Entity,
        stage_id: &str,
        action: &LoadedScenarioProgressionAction,
        placement: &mut RuntimeBuildingPlacementContext,
        resource_targets: &mut Query<&mut settlement::SettlementResourceTargets>,
    ) {
        let Some(handler) = self.handlers.get(action.id()) else {
            panic!(
                "missing scenario progression action handler `{}` for compiled stage",
                action.id()
            );
        };
        handler.execute(settlement, stage_id, action, placement, resource_targets);
    }
}

pub fn compile_progression_condition(
    scenario_id: &str,
    scenario_path: &str,
    condition: &ScenarioProgressionCondition,
) -> Result<LoadedScenarioProgressionCondition, ScenarioLoadError> {
    ScenarioProgressionConditionRegistry::shared().compile(scenario_id, scenario_path, condition)
}

pub fn compile_progression_action(
    scenario_id: &str,
    scenario_path: &str,
    action: &ScenarioProgressionAction,
    resource_catalog: &ResourceCatalog,
) -> Result<LoadedScenarioProgressionAction, ScenarioLoadError> {
    ScenarioProgressionActionRegistry::shared().compile(
        scenario_id,
        scenario_path,
        action,
        resource_catalog,
    )
}

pub fn progression_condition_matches(
    settlement: Entity,
    state: &ScenarioProgressionConditionState,
    condition: &LoadedScenarioProgressionCondition,
) -> bool {
    ScenarioProgressionConditionRegistry::shared().matches(settlement, state, condition)
}

pub fn project_progression_action_condition_state(
    settlement: Entity,
    action: &LoadedScenarioProgressionAction,
    state: &mut ScenarioProgressionConditionState,
) {
    ScenarioProgressionActionRegistry::shared().project_condition_state(settlement, action, state);
}

pub fn execute_progression_action(
    settlement: Entity,
    stage_id: &str,
    action: &LoadedScenarioProgressionAction,
    placement: &mut RuntimeBuildingPlacementContext,
    resource_targets: &mut Query<&mut settlement::SettlementResourceTargets>,
) {
    ScenarioProgressionActionRegistry::shared().execute(
        settlement,
        stage_id,
        action,
        placement,
        resource_targets,
    );
}

struct NoConstructionSitesConditionHandler;

impl ScenarioProgressionConditionHandler for NoConstructionSitesConditionHandler {
    fn id(&self) -> &'static str {
        NO_CONSTRUCTION_SITES_CONDITION_ID
    }

    fn compile(
        &self,
        scenario_id: &str,
        scenario_path: &str,
        condition: &ScenarioProgressionCondition,
    ) -> Result<LoadedScenarioProgressionCondition, ScenarioLoadError> {
        let payload: NoConstructionSitesConditionPayload =
            condition.decode_payload().map_err(|error| {
                invalid_progression_definition(
                    scenario_id,
                    scenario_path,
                    format!(
                        "invalid payload for progression condition `{}`: {error}",
                        condition.id()
                    ),
                )
            })?;
        Ok(LoadedScenarioProgressionCondition::new(
            condition.id(),
            payload,
        ))
    }

    fn matches(
        &self,
        settlement: Entity,
        state: &ScenarioProgressionConditionState,
        condition: &LoadedScenarioProgressionCondition,
    ) -> bool {
        let payload = condition
            .payload::<NoConstructionSitesConditionPayload>()
            .unwrap_or_else(|| {
                panic!(
                    "compiled progression condition `{}` should carry a no-construction-sites payload",
                    condition.id()
                )
            });
        !state.construction_sites_exist(settlement, payload.scope)
    }
}

struct QueueSitesActionHandler;

impl ScenarioProgressionActionHandler for QueueSitesActionHandler {
    fn id(&self) -> &'static str {
        QUEUE_SITES_ACTION_ID
    }

    fn compile(
        &self,
        scenario_id: &str,
        scenario_path: &str,
        action: &ScenarioProgressionAction,
        _resource_catalog: &ResourceCatalog,
    ) -> Result<LoadedScenarioProgressionAction, ScenarioLoadError> {
        let payload: QueueSitesActionPayload = action.decode_payload().map_err(|error| {
            invalid_progression_definition(
                scenario_id,
                scenario_path,
                format!(
                    "invalid payload for progression action `{}`: {error}",
                    action.id()
                ),
            )
        })?;
        let sites = payload
            .sites
            .into_iter()
            .map(|site| site.into_runtime(scenario_id, scenario_path, action.id()))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(LoadedScenarioProgressionAction::new(
            action.id(),
            CompiledQueueSitesActionPayload {
                sites: Box::leak(sites.into_boxed_slice()),
            },
        ))
    }

    fn project_condition_state(
        &self,
        settlement: Entity,
        action: &LoadedScenarioProgressionAction,
        state: &mut ScenarioProgressionConditionState,
    ) {
        let payload = action
            .payload::<CompiledQueueSitesActionPayload>()
            .unwrap_or_else(|| {
                panic!(
                    "compiled progression action `{}` should carry queue-sites payload",
                    action.id()
                )
            });
        if !payload.sites.is_empty() {
            state.mark_construction_sites_queued(settlement);
        }
    }

    fn execute(
        &self,
        settlement: Entity,
        stage_id: &str,
        action: &LoadedScenarioProgressionAction,
        placement: &mut RuntimeBuildingPlacementContext,
        _resource_targets: &mut Query<&mut settlement::SettlementResourceTargets>,
    ) {
        let payload = action
            .payload::<CompiledQueueSitesActionPayload>()
            .unwrap_or_else(|| {
                panic!(
                    "compiled progression action `{}` should carry queue-sites payload",
                    action.id()
                )
            });
        queue_progression_sites(placement, settlement, stage_id, payload.sites);
    }
}

struct RaiseResourceTargetMinimumsActionHandler;

impl ScenarioProgressionActionHandler for RaiseResourceTargetMinimumsActionHandler {
    fn id(&self) -> &'static str {
        RAISE_RESOURCE_TARGET_MINIMUMS_ACTION_ID
    }

    fn compile(
        &self,
        scenario_id: &str,
        scenario_path: &str,
        action: &ScenarioProgressionAction,
        resource_catalog: &ResourceCatalog,
    ) -> Result<LoadedScenarioProgressionAction, ScenarioLoadError> {
        let payload: RaiseResourceTargetMinimumsActionPayload =
            action.decode_payload().map_err(|error| {
                invalid_progression_definition(
                    scenario_id,
                    scenario_path,
                    format!(
                        "invalid payload for progression action `{}`: {error}",
                        action.id()
                    ),
                )
            })?;
        let targets = payload
            .targets
            .into_iter()
            .map(|target| {
                let resource = resource_catalog.resolve(&target.resource).map_err(|error| {
                    invalid_progression_definition(
                        scenario_id,
                        scenario_path,
                        format!(
                            "failed to resolve progression resource target `{}` in action `{}`: {error}",
                            target.resource,
                            action.id()
                        ),
                    )
                })?;
                Ok(LoadedScenarioResourceAmount {
                    resource,
                    amount: target.amount,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(LoadedScenarioProgressionAction::new(
            action.id(),
            CompiledRaiseResourceTargetMinimumsActionPayload {
                targets: targets.into_boxed_slice(),
            },
        ))
    }

    fn project_condition_state(
        &self,
        _settlement: Entity,
        _action: &LoadedScenarioProgressionAction,
        _state: &mut ScenarioProgressionConditionState,
    ) {
    }

    fn execute(
        &self,
        settlement: Entity,
        _stage_id: &str,
        action: &LoadedScenarioProgressionAction,
        _placement: &mut RuntimeBuildingPlacementContext,
        resource_targets: &mut Query<&mut settlement::SettlementResourceTargets>,
    ) {
        let payload = action
            .payload::<CompiledRaiseResourceTargetMinimumsActionPayload>()
            .unwrap_or_else(|| {
                panic!(
                    "compiled progression action `{}` should carry raised-target payload",
                    action.id()
                )
            });
        raise_progression_resource_target_minimums(resource_targets, settlement, &payload.targets);
    }
}

impl AuthoredConstructionSiteSpec {
    fn into_runtime(
        self,
        _scenario_id: &str,
        _scenario_path: &str,
        _action_id: &str,
    ) -> Result<ConstructionSiteSpec, ScenarioLoadError> {
        Ok(ConstructionSiteSpec {
            target: Box::leak(self.target.into_boxed_str()),
            position: GridPosition::new(self.position.x, self.position.y),
            state: match self.state {
                AuthoredConstructionState::Planned => ConstructionState::Planned,
                AuthoredConstructionState::Supplied => ConstructionState::Supplied,
                AuthoredConstructionState::UnderConstruction => {
                    ConstructionState::UnderConstruction
                }
                AuthoredConstructionState::Completed => ConstructionState::Completed,
            },
        })
    }
}

fn queue_progression_sites(
    placement: &mut RuntimeBuildingPlacementContext,
    settlement: Entity,
    stage_id: &str,
    sites: &[ConstructionSiteSpec],
) {
    for site in sites {
        let result = place_scripted_building_order(
            placement,
            ScriptedBuildingPlacement {
                settlement,
                building: site.target.into(),
                anchor: site.position,
            },
        );
        if let Err(error) = result {
            tracing::warn!(
                "Scenario progression stage `{stage_id}`: failed to place {:?} at {:?}: {error:?}",
                site.target,
                site.position
            );
        }
    }
}

fn raise_progression_resource_target_minimums(
    resource_targets: &mut Query<&mut settlement::SettlementResourceTargets>,
    settlement: Entity,
    targets_to_raise: &[LoadedScenarioResourceAmount],
) {
    if let Ok(mut resource_targets) = resource_targets.get_mut(settlement) {
        for target in targets_to_raise {
            let current = resource_targets.get(target.resource).unwrap_or_default();
            resource_targets.set(target.resource, current.max(target.amount));
        }
    }
}

fn invalid_progression_definition(
    scenario_id: &str,
    scenario_path: &str,
    reason: impl Into<Box<str>>,
) -> ScenarioLoadError {
    ScenarioLoadError::InvalidDefinition {
        scenario_id: scenario_id.into(),
        path: scenario_path.into(),
        reason: reason.into(),
    }
}
