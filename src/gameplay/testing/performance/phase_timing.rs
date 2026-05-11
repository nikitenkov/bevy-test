use bevy::app::RunFixedMainLoop;

use super::collector::{PerfTimingScope, profiling_trace_features_enabled};
use crate::gameplay::ai::AiFixedSet;
use crate::gameplay::jobs::JobsFixedSet;
use crate::gameplay::settlement::SettlementDirtyFlagSet;
use crate::gameplay::ui::{UiPhaseSet, ui_authored_data_ready};
use crate::gameplay::world::runtime::NavigationSyncSet;
use crate::gameplay::{GameplayFixedLoopSet, GameplayFrameSet, GameplaySimulationSet};
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct PhaseTimingKey {
    group: &'static str,
    name: &'static str,
}

#[derive(Default)]
struct PhaseTimingState {
    active: HashMap<PhaseTimingKey, ActivePhaseTiming>,
}

struct ActivePhaseTiming {
    _metric_scope: PerfTimingScope,
    _trace_span: Option<tracing::span::EnteredSpan>,
}

impl PhaseTimingState {
    fn begin(&mut self, key: PhaseTimingKey) {
        let trace_span = phase_trace_span(key);
        self.active.insert(
            key,
            ActivePhaseTiming {
                _metric_scope: PerfTimingScope::start(key.group, key.name),
                _trace_span: trace_span,
            },
        );
    }

    fn end(&mut self, key: PhaseTimingKey) {
        self.active.remove(&key);
    }
}

trait PhaseTimingMarker {
    const KEY: PhaseTimingKey;
}

fn begin_phase<P: PhaseTimingMarker>(mut state: NonSendMut<PhaseTimingState>) {
    state.begin(P::KEY);
}

fn end_phase<P: PhaseTimingMarker>(mut state: NonSendMut<PhaseTimingState>) {
    state.end(P::KEY);
}

fn phase_trace_span(key: PhaseTimingKey) -> Option<tracing::span::EnteredSpan> {
    if !profiling_trace_features_enabled() {
        return None;
    }

    match (key.group, key.name) {
        ("GameplayFrameSet", "InputCapture") => {
            Some(tracing::info_span!("GameplayFrameSet.InputCapture").entered())
        }
        ("GameplayFrameSet", "SettlementProjection") => {
            Some(tracing::info_span!("GameplayFrameSet.SettlementProjection").entered())
        }
        ("GameplayFrameSet", "EconomyBridge") => {
            Some(tracing::info_span!("GameplayFrameSet.EconomyBridge").entered())
        }
        ("GameplayFrameSet", "ConstructionBridge") => {
            Some(tracing::info_span!("GameplayFrameSet.ConstructionBridge").entered())
        }
        ("GameplayFrameSet", "JobsBridge") => {
            Some(tracing::info_span!("GameplayFrameSet.JobsBridge").entered())
        }
        ("GameplayFrameSet", "AiBridge") => {
            Some(tracing::info_span!("GameplayFrameSet.AiBridge").entered())
        }
        ("GameplayFrameSet", "Presentation") => {
            Some(tracing::info_span!("GameplayFrameSet.Presentation").entered())
        }
        ("GameplayFrameSet", "SimulationIngress") => {
            Some(tracing::info_span!("GameplayFrameSet.SimulationIngress").entered())
        }
        ("UiPhaseSet", "Interactions") => {
            Some(tracing::info_span!("UiPhaseSet.Interactions").entered())
        }
        ("UiPhaseSet", "ProjectionRefresh") => {
            Some(tracing::info_span!("UiPhaseSet.ProjectionRefresh").entered())
        }
        ("UiPhaseSet", "WidgetSync") => {
            Some(tracing::info_span!("UiPhaseSet.WidgetSync").entered())
        }
        ("GameplayFixedLoopSet", "SimulationIngress") => {
            Some(tracing::info_span!("GameplayFixedLoopSet.SimulationIngress").entered())
        }
        ("GameplaySimulationSet", "World") => {
            Some(tracing::info_span!("GameplaySimulationSet.World").entered())
        }
        ("GameplaySimulationSet", "Economy") => {
            Some(tracing::info_span!("GameplaySimulationSet.Economy").entered())
        }
        ("GameplaySimulationSet", "Construction") => {
            Some(tracing::info_span!("GameplaySimulationSet.Construction").entered())
        }
        ("GameplaySimulationSet", "Settlement") => {
            Some(tracing::info_span!("GameplaySimulationSet.Settlement").entered())
        }
        ("GameplaySimulationSet", "Ai") => {
            Some(tracing::info_span!("GameplaySimulationSet.Ai").entered())
        }
        ("JobsFixedSet", "PlanningCacheRefresh") => {
            Some(tracing::info_span!("JobsFixedSet.PlanningCacheRefresh").entered())
        }
        ("JobsFixedSet", "GatheringDemandDirtying") => {
            Some(tracing::info_span!("JobsFixedSet.GatheringDemandDirtying").entered())
        }
        ("JobsFixedSet", "HarvestRefresh") => {
            Some(tracing::info_span!("JobsFixedSet.HarvestRefresh").entered())
        }
        ("JobsFixedSet", "HuntRefresh") => {
            Some(tracing::info_span!("JobsFixedSet.HuntRefresh").entered())
        }
        ("JobsFixedSet", "TransferPlanningDirtying") => {
            Some(tracing::info_span!("JobsFixedSet.TransferPlanningDirtying").entered())
        }
        ("JobsFixedSet", "PublicStorageHaulRefresh") => {
            Some(tracing::info_span!("JobsFixedSet.PublicStorageHaulRefresh").entered())
        }
        ("JobsFixedSet", "ConstructionSupplyRefresh") => {
            Some(tracing::info_span!("JobsFixedSet.ConstructionSupplyRefresh").entered())
        }
        ("JobsFixedSet", "WorkstationInputRefresh") => {
            Some(tracing::info_span!("JobsFixedSet.WorkstationInputRefresh").entered())
        }
        ("JobsFixedSet", "ConstructionWorkRefresh") => {
            Some(tracing::info_span!("JobsFixedSet.ConstructionWorkRefresh").entered())
        }
        ("JobsFixedSet", "RecipeExecutionRefresh") => {
            Some(tracing::info_span!("JobsFixedSet.RecipeExecutionRefresh").entered())
        }
        ("JobsFixedSet", "WorkstationOutputRefresh") => {
            Some(tracing::info_span!("JobsFixedSet.WorkstationOutputRefresh").entered())
        }
        ("AiFixedSet", "Decide") => Some(tracing::info_span!("AiFixedSet.Decide").entered()),
        ("AiFixedSet", "Plan") => Some(tracing::info_span!("AiFixedSet.Plan").entered()),
        ("AiFixedSet", "Move") => Some(tracing::info_span!("AiFixedSet.Move").entered()),
        ("AiFixedSet", "Recover") => Some(tracing::info_span!("AiFixedSet.Recover").entered()),
        ("NavigationSyncSet", "DynamicBlockerRefresh") => {
            Some(tracing::info_span!("NavigationSyncSet.DynamicBlockerRefresh").entered())
        }
        _ => None,
    }
}

struct FrameInputCapture;
impl PhaseTimingMarker for FrameInputCapture {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "GameplayFrameSet",
        name: "InputCapture",
    };
}

struct FrameSettlementProjection;
impl PhaseTimingMarker for FrameSettlementProjection {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "GameplayFrameSet",
        name: "SettlementProjection",
    };
}

struct FrameEconomyBridge;
impl PhaseTimingMarker for FrameEconomyBridge {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "GameplayFrameSet",
        name: "EconomyBridge",
    };
}

struct FrameConstructionBridge;
impl PhaseTimingMarker for FrameConstructionBridge {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "GameplayFrameSet",
        name: "ConstructionBridge",
    };
}

struct FrameJobsBridge;
impl PhaseTimingMarker for FrameJobsBridge {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "GameplayFrameSet",
        name: "JobsBridge",
    };
}

struct FrameAiBridge;
impl PhaseTimingMarker for FrameAiBridge {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "GameplayFrameSet",
        name: "AiBridge",
    };
}

struct FramePresentation;
impl PhaseTimingMarker for FramePresentation {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "GameplayFrameSet",
        name: "Presentation",
    };
}

struct FrameSimulationIngress;
impl PhaseTimingMarker for FrameSimulationIngress {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "GameplayFrameSet",
        name: "SimulationIngress",
    };
}

struct UiInteractions;
impl PhaseTimingMarker for UiInteractions {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "UiPhaseSet",
        name: "Interactions",
    };
}

struct UiProjectionRefresh;
impl PhaseTimingMarker for UiProjectionRefresh {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "UiPhaseSet",
        name: "ProjectionRefresh",
    };
}

struct UiWidgetSync;
impl PhaseTimingMarker for UiWidgetSync {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "UiPhaseSet",
        name: "WidgetSync",
    };
}

struct FixedLoopSimulationIngress;
impl PhaseTimingMarker for FixedLoopSimulationIngress {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "GameplayFixedLoopSet",
        name: "SimulationIngress",
    };
}

struct SimulationWorld;
impl PhaseTimingMarker for SimulationWorld {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "GameplaySimulationSet",
        name: "World",
    };
}

struct SimulationEconomy;
impl PhaseTimingMarker for SimulationEconomy {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "GameplaySimulationSet",
        name: "Economy",
    };
}

struct SimulationConstruction;
impl PhaseTimingMarker for SimulationConstruction {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "GameplaySimulationSet",
        name: "Construction",
    };
}

struct SimulationSettlement;
impl PhaseTimingMarker for SimulationSettlement {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "GameplaySimulationSet",
        name: "Settlement",
    };
}

struct SimulationAi;
impl PhaseTimingMarker for SimulationAi {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "GameplaySimulationSet",
        name: "Ai",
    };
}

struct JobsPlanningCacheRefresh;
impl PhaseTimingMarker for JobsPlanningCacheRefresh {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "JobsFixedSet",
        name: "PlanningCacheRefresh",
    };
}

struct JobsBlockedWakeups;
impl PhaseTimingMarker for JobsBlockedWakeups {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "JobsFixedSet",
        name: "BlockedWakeups",
    };
}

struct JobsGatheringDemandDirtying;
impl PhaseTimingMarker for JobsGatheringDemandDirtying {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "JobsFixedSet",
        name: "GatheringDemandDirtying",
    };
}

struct JobsHarvestRefresh;
impl PhaseTimingMarker for JobsHarvestRefresh {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "JobsFixedSet",
        name: "HarvestRefresh",
    };
}

struct JobsHuntRefresh;
impl PhaseTimingMarker for JobsHuntRefresh {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "JobsFixedSet",
        name: "HuntRefresh",
    };
}

struct JobsTransferPlanningDirtying;
impl PhaseTimingMarker for JobsTransferPlanningDirtying {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "JobsFixedSet",
        name: "TransferPlanningDirtying",
    };
}

struct JobsPublicStorageHaulRefresh;
impl PhaseTimingMarker for JobsPublicStorageHaulRefresh {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "JobsFixedSet",
        name: "PublicStorageHaulRefresh",
    };
}

struct JobsConstructionSupplyRefresh;
impl PhaseTimingMarker for JobsConstructionSupplyRefresh {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "JobsFixedSet",
        name: "ConstructionSupplyRefresh",
    };
}

struct JobsWorkstationInputRefresh;
impl PhaseTimingMarker for JobsWorkstationInputRefresh {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "JobsFixedSet",
        name: "WorkstationInputRefresh",
    };
}

struct JobsConstructionWorkRefresh;
impl PhaseTimingMarker for JobsConstructionWorkRefresh {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "JobsFixedSet",
        name: "ConstructionWorkRefresh",
    };
}

struct JobsRecipeExecutionRefresh;
impl PhaseTimingMarker for JobsRecipeExecutionRefresh {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "JobsFixedSet",
        name: "RecipeExecutionRefresh",
    };
}

struct JobsWorkstationOutputRefresh;
impl PhaseTimingMarker for JobsWorkstationOutputRefresh {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "JobsFixedSet",
        name: "WorkstationOutputRefresh",
    };
}

struct AiDecide;
impl PhaseTimingMarker for AiDecide {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "AiFixedSet",
        name: "Decide",
    };
}

struct AiPlan;
impl PhaseTimingMarker for AiPlan {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "AiFixedSet",
        name: "Plan",
    };
}

struct AiMove;
impl PhaseTimingMarker for AiMove {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "AiFixedSet",
        name: "Move",
    };
}

struct AiRecover;
impl PhaseTimingMarker for AiRecover {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "AiFixedSet",
        name: "Recover",
    };
}

struct NavigationDynamicBlockerRefresh;
impl PhaseTimingMarker for NavigationDynamicBlockerRefresh {
    const KEY: PhaseTimingKey = PhaseTimingKey {
        group: "NavigationSyncSet",
        name: "DynamicBlockerRefresh",
    };
}

pub fn install_phase_timing(app: &mut App) {
    if app
        .world()
        .get_non_send_resource::<PhaseTimingState>()
        .is_some()
    {
        return;
    }

    app.insert_non_send_resource(PhaseTimingState::default())
        .add_systems(
            Update,
            begin_phase::<FrameInputCapture>.before(GameplayFrameSet::InputCapture),
        )
        .add_systems(
            Update,
            end_phase::<FrameInputCapture>
                .after(GameplayFrameSet::InputCapture)
                .before(GameplayFrameSet::SettlementProjection)
                .before(begin_phase::<FrameSettlementProjection>),
        )
        .add_systems(
            Update,
            begin_phase::<FrameSettlementProjection>.before(GameplayFrameSet::SettlementProjection),
        )
        .add_systems(
            Update,
            end_phase::<FrameSettlementProjection>
                .after(GameplayFrameSet::SettlementProjection)
                .before(GameplayFrameSet::EconomyBridge)
                .before(begin_phase::<FrameEconomyBridge>),
        )
        .add_systems(
            Update,
            begin_phase::<FrameEconomyBridge>.before(GameplayFrameSet::EconomyBridge),
        )
        .add_systems(
            Update,
            end_phase::<FrameEconomyBridge>
                .after(GameplayFrameSet::EconomyBridge)
                .before(GameplayFrameSet::ConstructionBridge)
                .before(begin_phase::<FrameConstructionBridge>),
        )
        .add_systems(
            Update,
            begin_phase::<FrameConstructionBridge>.before(GameplayFrameSet::ConstructionBridge),
        )
        .add_systems(
            Update,
            end_phase::<FrameConstructionBridge>
                .after(GameplayFrameSet::ConstructionBridge)
                .before(GameplayFrameSet::JobsBridge)
                .before(begin_phase::<FrameJobsBridge>),
        )
        .add_systems(
            Update,
            begin_phase::<FrameJobsBridge>.before(GameplayFrameSet::JobsBridge),
        )
        .add_systems(
            Update,
            end_phase::<FrameJobsBridge>
                .after(GameplayFrameSet::JobsBridge)
                .before(GameplayFrameSet::AiBridge)
                .before(begin_phase::<FrameAiBridge>),
        )
        .add_systems(
            Update,
            begin_phase::<FrameAiBridge>.before(GameplayFrameSet::AiBridge),
        )
        .add_systems(
            Update,
            end_phase::<FrameAiBridge>
                .after(GameplayFrameSet::AiBridge)
                .before(GameplayFrameSet::Presentation)
                .before(begin_phase::<FramePresentation>),
        )
        .add_systems(
            Update,
            begin_phase::<FramePresentation>.before(GameplayFrameSet::Presentation),
        )
        .add_systems(
            Update,
            begin_phase::<UiInteractions>
                .run_if(ui_authored_data_ready)
                .before(UiPhaseSet::Interactions),
        )
        .add_systems(
            Update,
            end_phase::<UiInteractions>
                .run_if(ui_authored_data_ready)
                .after(UiPhaseSet::Interactions)
                .before(UiPhaseSet::ProjectionRefresh)
                .before(begin_phase::<UiProjectionRefresh>),
        )
        .add_systems(
            Update,
            begin_phase::<UiProjectionRefresh>
                .run_if(ui_authored_data_ready)
                .before(UiPhaseSet::ProjectionRefresh),
        )
        .add_systems(
            Update,
            end_phase::<UiProjectionRefresh>
                .run_if(ui_authored_data_ready)
                .after(UiPhaseSet::ProjectionRefresh)
                .before(UiPhaseSet::WidgetSync)
                .before(begin_phase::<UiWidgetSync>),
        )
        .add_systems(
            Update,
            begin_phase::<UiWidgetSync>
                .run_if(ui_authored_data_ready)
                .before(UiPhaseSet::WidgetSync),
        )
        .add_systems(
            Update,
            end_phase::<UiWidgetSync>
                .run_if(ui_authored_data_ready)
                .after(UiPhaseSet::WidgetSync),
        )
        .add_systems(
            Update,
            end_phase::<FramePresentation>
                .after(GameplayFrameSet::Presentation)
                .before(GameplayFrameSet::SimulationIngress)
                .before(begin_phase::<FrameSimulationIngress>),
        )
        .add_systems(
            Update,
            begin_phase::<FrameSimulationIngress>.before(GameplayFrameSet::SimulationIngress),
        )
        .add_systems(
            Update,
            end_phase::<FrameSimulationIngress>.after(GameplayFrameSet::SimulationIngress),
        )
        .add_systems(
            RunFixedMainLoop,
            begin_phase::<FixedLoopSimulationIngress>
                .before(GameplayFixedLoopSet::SimulationIngress),
        )
        .add_systems(
            RunFixedMainLoop,
            end_phase::<FixedLoopSimulationIngress>.after(GameplayFixedLoopSet::SimulationIngress),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<SimulationWorld>.before(GameplaySimulationSet::World),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<SimulationWorld>
                .after(GameplaySimulationSet::World)
                .before(GameplaySimulationSet::Economy)
                .before(begin_phase::<SimulationEconomy>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<SimulationEconomy>.before(GameplaySimulationSet::Economy),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<SimulationEconomy>
                .after(GameplaySimulationSet::Economy)
                .before(GameplaySimulationSet::Construction)
                .before(begin_phase::<SimulationConstruction>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<SimulationConstruction>.before(GameplaySimulationSet::Construction),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<SimulationConstruction>
                .after(GameplaySimulationSet::Construction)
                .before(GameplaySimulationSet::Settlement)
                .before(begin_phase::<SimulationSettlement>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<SimulationSettlement>.before(GameplaySimulationSet::Settlement),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<SimulationSettlement>
                .after(GameplaySimulationSet::Settlement)
                .before(GameplaySimulationSet::Ai)
                .before(begin_phase::<NavigationDynamicBlockerRefresh>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<NavigationDynamicBlockerRefresh>
                .before(NavigationSyncSet::DynamicBlockerRefresh),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<NavigationDynamicBlockerRefresh>
                .after(NavigationSyncSet::DynamicBlockerRefresh)
                .before(GameplaySimulationSet::Ai)
                .before(begin_phase::<SimulationAi>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<SimulationAi>.before(GameplaySimulationSet::Ai),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<SimulationAi>
                .after(GameplaySimulationSet::Ai)
                .before(SettlementDirtyFlagSet::PlanningInputs)
                .before(begin_phase::<JobsPlanningCacheRefresh>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<JobsPlanningCacheRefresh>
                .after(end_phase::<SimulationAi>)
                .after(SettlementDirtyFlagSet::PlanningInputs)
                .before(JobsFixedSet::PlanningCacheRefresh),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<JobsPlanningCacheRefresh>
                .after(JobsFixedSet::PlanningCacheRefresh)
                .before(JobsFixedSet::BlockedWakeups)
                .before(begin_phase::<JobsBlockedWakeups>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<JobsBlockedWakeups>.before(JobsFixedSet::BlockedWakeups),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<JobsBlockedWakeups>
                .after(JobsFixedSet::BlockedWakeups)
                .before(JobsFixedSet::GatheringDemandDirtying)
                .before(begin_phase::<JobsGatheringDemandDirtying>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<JobsGatheringDemandDirtying>
                .before(JobsFixedSet::GatheringDemandDirtying),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<JobsGatheringDemandDirtying>
                .after(JobsFixedSet::GatheringDemandDirtying)
                .before(JobsFixedSet::HarvestRefresh)
                .before(begin_phase::<JobsHarvestRefresh>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<JobsHarvestRefresh>.before(JobsFixedSet::HarvestRefresh),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<JobsHarvestRefresh>
                .after(JobsFixedSet::HarvestRefresh)
                .before(JobsFixedSet::HuntRefresh)
                .before(begin_phase::<JobsHuntRefresh>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<JobsHuntRefresh>.before(JobsFixedSet::HuntRefresh),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<JobsHuntRefresh>
                .after(JobsFixedSet::HuntRefresh)
                .before(JobsFixedSet::TransferPlanningDirtying)
                .before(begin_phase::<JobsTransferPlanningDirtying>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<JobsTransferPlanningDirtying>
                .before(JobsFixedSet::TransferPlanningDirtying),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<JobsTransferPlanningDirtying>
                .after(JobsFixedSet::TransferPlanningDirtying)
                .before(JobsFixedSet::PublicStorageHaulRefresh)
                .before(begin_phase::<JobsPublicStorageHaulRefresh>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<JobsPublicStorageHaulRefresh>
                .before(JobsFixedSet::PublicStorageHaulRefresh),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<JobsPublicStorageHaulRefresh>
                .after(JobsFixedSet::PublicStorageHaulRefresh)
                .before(JobsFixedSet::ConstructionSupplyRefresh)
                .before(begin_phase::<JobsConstructionSupplyRefresh>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<JobsConstructionSupplyRefresh>
                .before(JobsFixedSet::ConstructionSupplyRefresh),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<JobsConstructionSupplyRefresh>
                .after(JobsFixedSet::ConstructionSupplyRefresh)
                .before(JobsFixedSet::WorkstationInputRefresh)
                .before(begin_phase::<JobsWorkstationInputRefresh>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<JobsWorkstationInputRefresh>
                .before(JobsFixedSet::WorkstationInputRefresh),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<JobsWorkstationInputRefresh>
                .after(JobsFixedSet::WorkstationInputRefresh)
                .before(JobsFixedSet::ConstructionWorkRefresh)
                .before(begin_phase::<JobsConstructionWorkRefresh>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<JobsConstructionWorkRefresh>
                .before(JobsFixedSet::ConstructionWorkRefresh),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<JobsConstructionWorkRefresh>
                .after(JobsFixedSet::ConstructionWorkRefresh)
                .before(JobsFixedSet::RecipeExecutionRefresh)
                .before(begin_phase::<JobsRecipeExecutionRefresh>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<JobsRecipeExecutionRefresh>.before(JobsFixedSet::RecipeExecutionRefresh),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<JobsRecipeExecutionRefresh>
                .after(JobsFixedSet::RecipeExecutionRefresh)
                .before(JobsFixedSet::WorkstationOutputRefresh)
                .before(begin_phase::<JobsWorkstationOutputRefresh>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<JobsWorkstationOutputRefresh>
                .before(JobsFixedSet::WorkstationOutputRefresh),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<JobsWorkstationOutputRefresh>.after(JobsFixedSet::WorkstationOutputRefresh),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<AiDecide>.before(AiFixedSet::Decide),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<AiDecide>
                .after(AiFixedSet::Decide)
                .before(AiFixedSet::Plan)
                .before(begin_phase::<AiPlan>),
        )
        .add_systems(FixedUpdate, begin_phase::<AiPlan>.before(AiFixedSet::Plan))
        .add_systems(
            FixedUpdate,
            end_phase::<AiPlan>
                .after(AiFixedSet::Plan)
                .before(AiFixedSet::Move)
                .before(begin_phase::<AiMove>),
        )
        .add_systems(FixedUpdate, begin_phase::<AiMove>.before(AiFixedSet::Move))
        .add_systems(
            FixedUpdate,
            end_phase::<AiMove>
                .after(AiFixedSet::Move)
                .before(AiFixedSet::Recover)
                .before(begin_phase::<AiRecover>),
        )
        .add_systems(
            FixedUpdate,
            begin_phase::<AiRecover>.before(AiFixedSet::Recover),
        )
        .add_systems(
            FixedUpdate,
            end_phase::<AiRecover>.after(AiFixedSet::Recover),
        );
}

#[cfg(test)]
mod tests {
    use super::install_phase_timing;
    use crate::gameplay::ai::AiFixedSet;
    use crate::gameplay::jobs::JobsFixedSet;
    use crate::gameplay::settlement::SettlementDirtyFlagSet;
    use crate::gameplay::testing::performance::PerformanceCollector;
    use crate::gameplay::{
        GameplayFixedLoopSet, GameplayFrameSet, GameplaySimulationSet, configure_gameplay_schedule,
    };

    use super::*;

    fn record_update() {}
    fn record_fixed_loop() {}
    fn record_fixed() {}

    #[derive(Resource, Default, Debug, PartialEq, Eq)]
    struct PhaseActivityTrace(Vec<PhaseActivitySnapshot>);

    #[derive(Debug, PartialEq, Eq)]
    struct PhaseActivitySnapshot {
        label: &'static str,
        ai_active: bool,
        jobs_active: bool,
    }

    fn capture_phase_activity(
        label: &'static str,
        state: &PhaseTimingState,
        trace: &mut PhaseActivityTrace,
    ) {
        trace.0.push(PhaseActivitySnapshot {
            label,
            ai_active: state.active.contains_key(&SimulationAi::KEY),
            jobs_active: state.active.contains_key(&JobsPlanningCacheRefresh::KEY),
        });
    }

    fn capture_phase_activity_during_ai(
        state: NonSend<PhaseTimingState>,
        mut trace: ResMut<PhaseActivityTrace>,
    ) {
        capture_phase_activity("simulation_ai", &state, &mut trace);
    }

    fn capture_phase_activity_during_planning_inputs(
        state: NonSend<PhaseTimingState>,
        mut trace: ResMut<PhaseActivityTrace>,
    ) {
        capture_phase_activity("planning_inputs", &state, &mut trace);
    }

    fn capture_phase_activity_during_jobs_refresh(
        state: NonSend<PhaseTimingState>,
        mut trace: ResMut<PhaseActivityTrace>,
    ) {
        capture_phase_activity("jobs_planning_refresh", &state, &mut trace);
    }

    #[test]
    fn phase_timing_records_schedule_owner_groups() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        configure_gameplay_schedule(&mut app);
        app.configure_sets(
            FixedUpdate,
            (
                JobsFixedSet::PlanningCacheRefresh,
                JobsFixedSet::BlockedWakeups,
                JobsFixedSet::GatheringDemandDirtying,
                JobsFixedSet::HarvestRefresh,
                JobsFixedSet::HuntRefresh,
                JobsFixedSet::TransferPlanningDirtying,
                JobsFixedSet::PublicStorageHaulRefresh,
                JobsFixedSet::ConstructionSupplyRefresh,
                JobsFixedSet::WorkstationInputRefresh,
                JobsFixedSet::ConstructionWorkRefresh,
                JobsFixedSet::RecipeExecutionRefresh,
                JobsFixedSet::WorkstationOutputRefresh,
            )
                .chain(),
        );
        app.configure_sets(
            FixedUpdate,
            (
                AiFixedSet::Decide,
                AiFixedSet::Plan,
                AiFixedSet::Move,
                AiFixedSet::Recover,
            )
                .chain()
                .in_set(GameplaySimulationSet::Ai),
        );
        app.configure_sets(
            FixedUpdate,
            NavigationSyncSet::DynamicBlockerRefresh
                .after(GameplaySimulationSet::Settlement)
                .before(GameplaySimulationSet::Ai),
        );
        app.configure_sets(
            Update,
            (
                UiPhaseSet::Interactions,
                UiPhaseSet::ProjectionRefresh,
                UiPhaseSet::WidgetSync,
            )
                .chain()
                .in_set(GameplayFrameSet::Presentation),
        );
        install_phase_timing(&mut app);
        app.add_systems(Update, record_update.in_set(GameplayFrameSet::InputCapture))
            .add_systems(
                Update,
                record_update.in_set(GameplayFrameSet::SimulationIngress),
            )
            .add_systems(
                Update,
                (
                    record_update.in_set(UiPhaseSet::Interactions),
                    record_update.in_set(UiPhaseSet::ProjectionRefresh),
                    record_update.in_set(UiPhaseSet::WidgetSync),
                ),
            )
            .add_systems(
                RunFixedMainLoop,
                record_fixed_loop.in_set(GameplayFixedLoopSet::SimulationIngress),
            )
            .add_systems(
                FixedUpdate,
                record_fixed.in_set(GameplaySimulationSet::World),
            )
            .add_systems(
                FixedUpdate,
                record_fixed.in_set(JobsFixedSet::PlanningCacheRefresh),
            )
            .add_systems(
                FixedUpdate,
                record_fixed.in_set(JobsFixedSet::BlockedWakeups),
            )
            .add_systems(
                FixedUpdate,
                record_fixed.in_set(JobsFixedSet::HarvestRefresh),
            )
            .add_systems(FixedUpdate, record_fixed.in_set(AiFixedSet::Decide))
            .insert_resource(crate::gameplay::ui::UiAuthoredDataBootstrapStatus::Ready)
            .init_resource::<crate::gameplay::ui::UiState>();

        let collector = PerformanceCollector::default();
        let _collector_session = collector.activate();

        app.world_mut().run_schedule(Update);
        app.world_mut().run_schedule(RunFixedMainLoop);
        app.world_mut().run_schedule(FixedUpdate);

        let snapshot = collector.snapshot();
        let frame_group = snapshot
            .iter()
            .find(|group| group.name == "GameplayFrameSet")
            .expect("frame timings should be recorded");
        assert_eq!(frame_group.timings["InputCapture"].count, 1);
        assert_eq!(frame_group.timings["SimulationIngress"].count, 1);

        let ui_phase_group = snapshot
            .iter()
            .find(|group| group.name == "UiPhaseSet")
            .expect("ui phase timings should be recorded");
        assert_eq!(ui_phase_group.timings["Interactions"].count, 1);
        assert_eq!(ui_phase_group.timings["ProjectionRefresh"].count, 1);
        assert_eq!(ui_phase_group.timings["WidgetSync"].count, 1);

        let fixed_loop_group = snapshot
            .iter()
            .find(|group| group.name == "GameplayFixedLoopSet")
            .expect("fixed loop timings should be recorded");
        assert_eq!(fixed_loop_group.timings["SimulationIngress"].count, 1);

        let simulation_group = snapshot
            .iter()
            .find(|group| group.name == "GameplaySimulationSet")
            .expect("simulation timings should be recorded");
        assert_eq!(simulation_group.timings["World"].count, 1);

        let jobs_group = snapshot
            .iter()
            .find(|group| group.name == "JobsFixedSet")
            .expect("jobs timings should be recorded");
        assert_eq!(jobs_group.timings["PlanningCacheRefresh"].count, 1);
        assert_eq!(jobs_group.timings["BlockedWakeups"].count, 1);
        assert_eq!(jobs_group.timings["GatheringDemandDirtying"].count, 1);
        assert_eq!(jobs_group.timings["HarvestRefresh"].count, 1);
        assert_eq!(jobs_group.timings["HuntRefresh"].count, 1);
        assert_eq!(jobs_group.timings["TransferPlanningDirtying"].count, 1);
        assert_eq!(jobs_group.timings["PublicStorageHaulRefresh"].count, 1);
        assert_eq!(jobs_group.timings["ConstructionSupplyRefresh"].count, 1);
        assert_eq!(jobs_group.timings["WorkstationInputRefresh"].count, 1);
        assert_eq!(jobs_group.timings["ConstructionWorkRefresh"].count, 1);
        assert_eq!(jobs_group.timings["RecipeExecutionRefresh"].count, 1);
        assert_eq!(jobs_group.timings["WorkstationOutputRefresh"].count, 1);

        let ai_group = snapshot
            .iter()
            .find(|group| group.name == "AiFixedSet")
            .expect("ai timings should be recorded");
        assert_eq!(ai_group.timings["Decide"].count, 1);

        let navigation_group = snapshot
            .iter()
            .find(|group| group.name == "NavigationSyncSet")
            .expect("navigation sync timings should be recorded");
        assert_eq!(navigation_group.timings["DynamicBlockerRefresh"].count, 1);
    }

    #[test]
    fn jobs_planning_cache_refresh_starts_after_ai_and_dirty_flags() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        configure_gameplay_schedule(&mut app);
        app.configure_sets(
            FixedUpdate,
            (
                JobsFixedSet::PlanningCacheRefresh,
                JobsFixedSet::BlockedWakeups,
                JobsFixedSet::GatheringDemandDirtying,
                JobsFixedSet::HarvestRefresh,
                JobsFixedSet::HuntRefresh,
                JobsFixedSet::TransferPlanningDirtying,
                JobsFixedSet::PublicStorageHaulRefresh,
                JobsFixedSet::ConstructionSupplyRefresh,
                JobsFixedSet::WorkstationInputRefresh,
                JobsFixedSet::ConstructionWorkRefresh,
                JobsFixedSet::RecipeExecutionRefresh,
                JobsFixedSet::WorkstationOutputRefresh,
            )
                .chain(),
        );
        app.configure_sets(
            FixedUpdate,
            (
                AiFixedSet::Decide,
                AiFixedSet::Plan,
                AiFixedSet::Move,
                AiFixedSet::Recover,
            )
                .chain()
                .in_set(GameplaySimulationSet::Ai),
        );
        app.configure_sets(
            FixedUpdate,
            NavigationSyncSet::DynamicBlockerRefresh
                .after(GameplaySimulationSet::Settlement)
                .before(GameplaySimulationSet::Ai),
        );
        app.configure_sets(
            FixedUpdate,
            SettlementDirtyFlagSet::PlanningInputs.after(GameplaySimulationSet::Ai),
        );
        install_phase_timing(&mut app);
        app.init_resource::<PhaseActivityTrace>()
            .add_systems(
                FixedUpdate,
                capture_phase_activity_during_ai.in_set(GameplaySimulationSet::Ai),
            )
            .add_systems(
                FixedUpdate,
                capture_phase_activity_during_planning_inputs
                    .in_set(SettlementDirtyFlagSet::PlanningInputs),
            )
            .add_systems(
                FixedUpdate,
                capture_phase_activity_during_jobs_refresh
                    .in_set(JobsFixedSet::PlanningCacheRefresh),
            );

        app.world_mut().run_schedule(FixedUpdate);

        assert_eq!(
            app.world().resource::<PhaseActivityTrace>().0,
            vec![
                PhaseActivitySnapshot {
                    label: "simulation_ai",
                    ai_active: true,
                    jobs_active: false,
                },
                PhaseActivitySnapshot {
                    label: "planning_inputs",
                    ai_active: false,
                    jobs_active: false,
                },
                PhaseActivitySnapshot {
                    label: "jobs_planning_refresh",
                    ai_active: false,
                    jobs_active: true,
                },
            ]
        );
    }
}
