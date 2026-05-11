mod inspection_refresh;
mod selection_refresh;
mod settlement_hud_refresh;

use super::UiPhaseSet;
use crate::gameplay::read_model as gameplay_read_model;
use crate::gameplay::testing::performance::{
    AppPerformanceCollector, PerfTimingScope, PerformanceCollector,
    profiling_trace_features_enabled,
};
use crate::prelude::*;

/// Run-condition helper for UI sync systems that watch for newly spawned widget entities.
///
/// Wraps `Query<(), Added<C>>` with an `.any()` method, replacing the repetitive
/// `Query<(), Added<C>>` + `!query.is_empty()` pattern in `should_sync_*` functions.
/// Use together with a `UiFramePresentationDirty` lane check at the call site so the
/// trigger reason stays visible:
///
/// ```ignore
/// fn should_sync_warning_banner(
///     dirty: Res<UiFramePresentationDirty>,
///     new_banners: NewWidgets<WarningBanner>,
/// ) -> bool {
///     dirty.contains(UiFramePresentationDirty::DIAGNOSTICS) || new_banners.any()
/// }
/// ```
#[derive(SystemParam)]
pub struct NewWidgets<'w, 's, C: Component> {
    query: Query<'w, 's, (), Added<C>>,
}

impl<C: Component> NewWidgets<'_, '_, C> {
    /// Returns `true` if any entity with component `C` was added this frame.
    pub fn any(&self) -> bool {
        !self.query.is_empty()
    }
}

pub struct UiFrameReadModelPlugin;
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UiProjectionReadModelRefreshSet;

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
enum UiFrameReadModelSeedState {
    #[default]
    Pending,
    Seeded,
}

impl UiFrameReadModelSeedState {
    const fn needs_seed(self) -> bool {
        matches!(self, Self::Pending)
    }
}

bitflags::bitflags! {
    /// Tracks which UI projection lanes are dirty for the current frame.
    ///
    /// Each constant represents a single projection concern. Add a new constant here to grow the
    /// set of tracked lanes; `seeded()` and lane merging do not require any other edits.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct UiFramePresentationDirty: u16 {
        const SELECTED_INSPECTION = 1 << 0;
        const INSPECTION          = 1 << 1;
        const GAME_TIME           = 1 << 2;
        const DIAGNOSTICS         = 1 << 3;
        const MANAGEMENT_ACTIONS  = 1 << 4;
        const MANAGEMENT_VALUES   = 1 << 5;
        const MANAGEMENT_SUMMARIES = 1 << 6;
        const HUD_TEXT            = 1 << 7;
    }
}

impl Resource for UiFramePresentationDirty {}

impl UiFramePresentationDirty {
    /// Returns a dirty set with every lane set, used on the initial seed frame so all UI
    /// surfaces hydrate regardless of which summary fields changed.
    pub fn seeded() -> Self {
        Self::all()
    }

    fn from_summary(summary: gameplay_read_model::UiFrameRefreshSummary) -> Self {
        let mut dirty = Self::empty();
        if summary.selected_inspection_changed {
            dirty.insert(Self::SELECTED_INSPECTION);
        }
        if summary.job_snapshots_refreshed {
            dirty.insert(Self::INSPECTION);
        }
        if summary.game_time_changed {
            dirty.insert(Self::GAME_TIME);
        }
        if summary.diagnostics_refreshed || summary.simulation_speed_changed {
            dirty.insert(Self::DIAGNOSTICS);
        }
        if summary.management_actions_refreshed {
            dirty.insert(Self::MANAGEMENT_ACTIONS);
        }
        if summary.management_values_refreshed {
            dirty.insert(Self::MANAGEMENT_VALUES);
        }
        if summary.management_summaries_refreshed {
            dirty.insert(Self::MANAGEMENT_SUMMARIES);
        }
        if summary.hud_text_refreshed {
            dirty.insert(Self::HUD_TEXT);
        }
        dirty
    }

    /// Returns `true` when any lane that feeds the inspection projection panel is dirty.
    pub fn inspection_projection(self) -> bool {
        self.intersects(Self::SELECTED_INSPECTION | Self::INSPECTION | Self::DIAGNOSTICS)
    }
}

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct UiProjectionRefreshLane: u8 {
        const SELECTION         = 1 << 0;
        const INSPECTION        = 1 << 1;
        const SETTLEMENT_HUD    = 1 << 2;
    }
}

#[derive(Resource, Debug, Clone, PartialEq)]
pub struct UiProjectionRefreshPlanState {
    lanes: UiProjectionRefreshLane,
    plan: gameplay_read_model::UiFrameRefreshPlan,
}

#[derive(Clone, Copy)]
struct UiProjectionRefreshFeatureDescriptor {
    lane: UiProjectionRefreshLane,
    extend_refresh_lanes:
        fn(&gameplay_read_model::UiFrameRefreshSummary, &mut UiProjectionRefreshLane),
    extend_plan_for_forced_lane: Option<fn(&mut gameplay_read_model::UiFrameRefreshPlan)>,
}

const UI_PROJECTION_REFRESH_FEATURES: [UiProjectionRefreshFeatureDescriptor; 3] = [
    selection_refresh::DESCRIPTOR,
    inspection_refresh::DESCRIPTOR,
    settlement_hud_refresh::DESCRIPTOR,
];

impl Default for UiProjectionRefreshPlanState {
    fn default() -> Self {
        Self {
            lanes: UiProjectionRefreshLane::empty(),
            plan: gameplay_read_model::UiFrameRefreshPlan {
                summary: gameplay_read_model::UiFrameRefreshSummary::default(),
                active_settlement: None,
                selected_inspection: gameplay_read_model::SelectedInspectionProjection::default(),
                game_time: default(),
                game_time_config: default(),
                simulation_speed: gameplay_read_model::diagnostics::SimulationSpeedDiagnostics {
                    paused: false,
                    relative_speed: 1.0,
                },
                management_build_context: None,
                full_diagnostics_refresh: false,
            },
        }
    }
}

fn ui_frame_read_model_needs_seed(seed_state: Option<Res<UiFrameReadModelSeedState>>) -> bool {
    seed_state
        .as_deref()
        .is_some_and(|state| state.needs_seed())
}

fn ui_frame_read_model_can_seed(
    authored_data_status: Option<Res<crate::gameplay::ui::UiAuthoredDataBootstrapStatus>>,
    construction_catalog: Option<Res<crate::gameplay::construction::prelude::ConstructionCatalog>>,
    recipe_catalog: Option<Res<crate::gameplay::crafting::RecipeCatalog>>,
    resource_catalog: Option<Res<crate::gameplay::economy::ResourceCatalog>>,
) -> bool {
    matches!(
        authored_data_status.as_deref(),
        Some(crate::gameplay::ui::UiAuthoredDataBootstrapStatus::Ready)
    ) && construction_catalog.is_some()
        && recipe_catalog.is_some()
        && resource_catalog.is_some()
}

fn seed_ui_frame_read_model(
    queries: gameplay_read_model::UiFrameReadModelQueries,
    mut dirty: ResMut<UiFramePresentationDirty>,
    mut ui_frame: ResMut<gameplay_read_model::UiFrameReadModel>,
    mut seed_state: ResMut<UiFrameReadModelSeedState>,
) {
    ui_frame.set_if_neq(gameplay_read_model::collect_ui_frame_read_model(&queries));
    dirty.set_if_neq(UiFramePresentationDirty::seeded());
    seed_state.set_if_neq(UiFrameReadModelSeedState::Seeded);
}

fn ui_frame_read_model_perf_scope(
    perf_collector: Option<&PerformanceCollector>,
    name: &'static str,
) -> PerfTimingScope {
    PerfTimingScope::start_with_collector(perf_collector, "UiFrameReadModel", name)
}

fn record_ui_frame_refresh_summary(
    perf_collector: Option<&PerformanceCollector>,
    summary: gameplay_read_model::UiFrameRefreshSummary,
) {
    let Some(perf_collector) = perf_collector else {
        return;
    };
    if summary.is_noop() {
        perf_collector.increment_counter("UiFrameReadModel", "noop_refreshes_total");
    }
    if summary.job_snapshots_refreshed {
        perf_collector.increment_counter("UiFrameReadModel", "job_snapshot_refreshes_total");
    }
    if summary.harvest_sources_refreshed {
        perf_collector.increment_counter("UiFrameReadModel", "harvest_source_refreshes_total");
    }
    if summary.diagnostics_refreshed {
        perf_collector.increment_counter("UiFrameReadModel", "diagnostics_refreshes_total");
    }
    if summary.management_refreshed() {
        perf_collector.increment_counter("UiFrameReadModel", "management_refreshes_total");
    }
    if summary.management_actions_refreshed {
        perf_collector.increment_counter("UiFrameReadModel", "management_action_refreshes_total");
    }
    if summary.management_values_refreshed {
        perf_collector.increment_counter("UiFrameReadModel", "management_value_refreshes_total");
    }
    if summary.management_summaries_refreshed {
        perf_collector.increment_counter("UiFrameReadModel", "management_summary_refreshes_total");
    }
    if summary.hud_text_refreshed {
        perf_collector.increment_counter("UiFrameReadModel", "hud_text_refreshes_total");
    }
}

fn reset_ui_projection_refresh_state(
    mut dirty: ResMut<UiFramePresentationDirty>,
    mut plan_state: ResMut<UiProjectionRefreshPlanState>,
) {
    dirty.set_if_neq(UiFramePresentationDirty::default());
    plan_state.set_if_neq(UiProjectionRefreshPlanState::default());
}

fn should_refresh_active_settlement_context(
    frame: Res<gameplay_read_model::UiFrameReadModel>,
    mut dirty: gameplay_read_model::ActiveSettlementSelectionDirtyQueries,
) -> bool {
    frame.is_added() || dirty.selection_changed()
}

pub fn timed_refresh_ui_frame_active_settlement_context(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    queries: gameplay_read_model::ActiveSettlementSelectionQueries,
    mut plan_state: ResMut<UiProjectionRefreshPlanState>,
    mut ui_frame: ResMut<gameplay_read_model::UiFrameReadModel>,
) {
    let _trace_span = profiling_trace_features_enabled().then(|| {
        tracing::info_span!("UiFrameReadModel.refresh_active_settlement_context").entered()
    });
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ui_frame_read_model_perf_scope(
        perf_collector,
        "refresh_ui_frame_active_settlement_context",
    );
    let next = gameplay_read_model::collect_active_settlement_context(&queries);
    if ui_frame.active_settlement != next {
        ui_frame.active_settlement = next;
        plan_state
            .lanes
            .insert(UiProjectionRefreshLane::SETTLEMENT_HUD);
    }
}

fn project_refresh_lanes(
    summary: gameplay_read_model::UiFrameRefreshSummary,
    forced_lanes: UiProjectionRefreshLane,
) -> UiProjectionRefreshLane {
    let mut lanes = forced_lanes;
    for descriptor in UI_PROJECTION_REFRESH_FEATURES {
        (descriptor.extend_refresh_lanes)(&summary, &mut lanes);
    }
    lanes
}

fn extend_plan_for_forced_lanes(
    mut plan: gameplay_read_model::UiFrameRefreshPlan,
    forced_lanes: UiProjectionRefreshLane,
) -> gameplay_read_model::UiFrameRefreshPlan {
    for descriptor in UI_PROJECTION_REFRESH_FEATURES {
        if !forced_lanes.contains(descriptor.lane) {
            continue;
        }
        if let Some(extend_plan) = descriptor.extend_plan_for_forced_lane {
            extend_plan(&mut plan);
        }
    }
    plan
}

fn plan_ui_projection_refresh(
    queries: gameplay_read_model::UiFrameReadModelQueries,
    dirty: gameplay_read_model::UiFrameReadModelDirtyQueries,
    ui_frame: Res<gameplay_read_model::UiFrameReadModel>,
    mut plan_state: ResMut<UiProjectionRefreshPlanState>,
) {
    let forced_lanes = plan_state.lanes;
    let mut dirty = dirty;
    let plan = gameplay_read_model::compute_ui_frame_refresh_plan(&queries, &mut dirty, &ui_frame);
    let plan = extend_plan_for_forced_lanes(plan, forced_lanes);
    plan_state.set_if_neq(UiProjectionRefreshPlanState {
        lanes: project_refresh_lanes(plan.summary, UiProjectionRefreshLane::empty()),
        plan,
    });
}

fn merge_ui_frame_presentation_dirty(
    dirty: &mut UiFramePresentationDirty,
    summary: gameplay_read_model::UiFrameRefreshSummary,
) {
    dirty.insert(UiFramePresentationDirty::from_summary(summary));
}

impl Plugin for UiFrameReadModelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<gameplay_read_model::UiFrameReadModel>()
            .init_resource::<UiFramePresentationDirty>()
            .init_resource::<UiFrameReadModelSeedState>()
            .init_resource::<UiProjectionRefreshPlanState>()
            .configure_sets(
                Update,
                UiProjectionReadModelRefreshSet.in_set(UiPhaseSet::ProjectionRefresh),
            )
            .add_systems(
                Update,
                reset_ui_projection_refresh_state
                    .in_set(crate::gameplay::GameplayFrameSet::Presentation)
                    .before(seed_ui_frame_read_model)
                    .before(super::UiPhaseSet::Interactions),
            )
            .add_systems(
                Update,
                timed_refresh_ui_frame_active_settlement_context
                    .run_if(should_refresh_active_settlement_context)
                    .in_set(UiPhaseSet::Interactions),
            )
            .add_systems(
                Update,
                seed_ui_frame_read_model
                    .run_if(ui_frame_read_model_can_seed)
                    .run_if(ui_frame_read_model_needs_seed)
                    .in_set(crate::gameplay::GameplayFrameSet::Presentation)
                    .before(super::UiPhaseSet::Interactions),
            )
            .add_systems(
                Update,
                plan_ui_projection_refresh
                    .before(UiProjectionReadModelRefreshSet)
                    .in_set(UiPhaseSet::ProjectionRefresh),
            )
            .add_systems(
                Update,
                (
                    selection_refresh::timed_refresh_ui_frame_projection
                        .run_if(selection_refresh::projection_dirty),
                    inspection_refresh::timed_refresh_ui_frame_projection
                        .run_if(inspection_refresh::projection_dirty),
                    settlement_hud_refresh::timed_refresh_ui_frame_projection
                        .run_if(settlement_hud_refresh::projection_dirty),
                )
                    .chain()
                    .in_set(UiProjectionReadModelRefreshSet),
            );
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn seed_state_defaults_to_pending() {
        assert_eq!(
            UiFrameReadModelSeedState::default(),
            UiFrameReadModelSeedState::Pending
        );
    }

    #[test]
    fn seeded_state_does_not_rely_on_frame_payload_shape() {
        let mut world = World::new();
        world.insert_resource(gameplay_read_model::UiFrameReadModel::default());
        world.insert_resource(UiFrameReadModelSeedState::Seeded);

        let mut state = SystemState::<Option<Res<UiFrameReadModelSeedState>>>::new(&mut world);
        let seed_state = state.get(&world);
        assert!(
            !ui_frame_read_model_needs_seed(seed_state),
            "seed readiness should be tracked explicitly instead of by any frame payload shape"
        );
    }

    #[test]
    fn frame_seed_waits_for_authored_data_ready_status() {
        let mut world = World::new();
        crate::gameplay::ui::testing::ensure_ui_test_bootstrap(&mut world);
        world.insert_resource(crate::gameplay::ui::UiAuthoredDataBootstrapStatus::Loading);

        let mut state = SystemState::<(
            Option<Res<crate::gameplay::ui::UiAuthoredDataBootstrapStatus>>,
            Option<Res<crate::gameplay::construction::prelude::ConstructionCatalog>>,
            Option<Res<crate::gameplay::crafting::RecipeCatalog>>,
            Option<Res<crate::gameplay::economy::ResourceCatalog>>,
        )>::new(&mut world);
        {
            let (authored_data_status, construction_catalog, recipe_catalog, resource_catalog) =
                state.get(&world);
            assert!(!ui_frame_read_model_can_seed(
                authored_data_status,
                construction_catalog,
                recipe_catalog,
                resource_catalog,
            ));
        }

        *world.resource_mut::<crate::gameplay::ui::UiAuthoredDataBootstrapStatus>() =
            crate::gameplay::ui::UiAuthoredDataBootstrapStatus::Ready;

        let (authored_data_status, construction_catalog, recipe_catalog, resource_catalog) =
            state.get(&world);
        assert!(ui_frame_read_model_can_seed(
            authored_data_status,
            construction_catalog,
            recipe_catalog,
            resource_catalog,
        ));
    }

    #[test]
    fn projected_refresh_lanes_map_selection_changes() {
        let lanes = project_refresh_lanes(
            gameplay_read_model::UiFrameRefreshSummary {
                selected_inspection_changed: true,
                ..default()
            },
            UiProjectionRefreshLane::empty(),
        );

        assert!(lanes.contains(UiProjectionRefreshLane::SELECTION));
        assert!(!lanes.contains(UiProjectionRefreshLane::INSPECTION));
    }

    #[test]
    fn summary_to_dirty_maps_job_snapshot_refreshes_to_inspection_projection() {
        let next =
            UiFramePresentationDirty::from_summary(gameplay_read_model::UiFrameRefreshSummary {
                job_snapshots_refreshed: true,
                ..default()
            });

        assert!(next.inspection_projection());
        assert!(next.contains(UiFramePresentationDirty::INSPECTION));
    }

    #[test]
    fn forced_settlement_hud_lane_extends_diagnostics_management_and_text_refreshes() {
        let plan = extend_plan_for_forced_lanes(
            UiProjectionRefreshPlanState::default().plan,
            UiProjectionRefreshLane::SETTLEMENT_HUD,
        );

        assert!(plan.summary.diagnostics_refreshed);
        assert!(plan.summary.management_actions_refreshed);
        assert!(plan.summary.management_values_refreshed);
        assert!(plan.summary.management_summaries_refreshed);
        assert!(plan.summary.hud_text_refreshed);
        assert!(plan.full_diagnostics_refresh);
    }

    #[test]
    fn projection_refresh_feature_descriptors_cover_each_known_lane_once() {
        let lanes = UI_PROJECTION_REFRESH_FEATURES
            .into_iter()
            .fold(UiProjectionRefreshLane::empty(), |acc, descriptor| {
                acc | descriptor.lane
            });

        assert_eq!(
            lanes,
            UiProjectionRefreshLane::SELECTION
                | UiProjectionRefreshLane::INSPECTION
                | UiProjectionRefreshLane::SETTLEMENT_HUD
        );
    }

    #[test]
    fn seeded_dirty_contains_all_lanes() {
        let seeded = UiFramePresentationDirty::seeded();
        assert!(seeded.contains(UiFramePresentationDirty::SELECTED_INSPECTION));
        assert!(seeded.contains(UiFramePresentationDirty::INSPECTION));
        assert!(seeded.contains(UiFramePresentationDirty::GAME_TIME));
        assert!(seeded.contains(UiFramePresentationDirty::DIAGNOSTICS));
        assert!(seeded.contains(UiFramePresentationDirty::MANAGEMENT_ACTIONS));
        assert!(seeded.contains(UiFramePresentationDirty::MANAGEMENT_VALUES));
        assert!(seeded.contains(UiFramePresentationDirty::MANAGEMENT_SUMMARIES));
        assert!(seeded.contains(UiFramePresentationDirty::HUD_TEXT));
    }

    #[test]
    fn lane_merge_unions_set_lanes() {
        let a = UiFramePresentationDirty::GAME_TIME | UiFramePresentationDirty::HUD_TEXT;
        let b = UiFramePresentationDirty::DIAGNOSTICS
            | UiFramePresentationDirty::MANAGEMENT_ACTIONS
            | UiFramePresentationDirty::MANAGEMENT_VALUES
            | UiFramePresentationDirty::MANAGEMENT_SUMMARIES;
        let merged = a | b;
        assert!(merged.contains(UiFramePresentationDirty::GAME_TIME));
        assert!(merged.contains(UiFramePresentationDirty::HUD_TEXT));
        assert!(merged.contains(UiFramePresentationDirty::DIAGNOSTICS));
        assert!(merged.contains(UiFramePresentationDirty::MANAGEMENT_ACTIONS));
        assert!(merged.contains(UiFramePresentationDirty::MANAGEMENT_VALUES));
        assert!(merged.contains(UiFramePresentationDirty::MANAGEMENT_SUMMARIES));
        assert!(!merged.contains(UiFramePresentationDirty::SELECTED_INSPECTION));
        assert!(!merged.contains(UiFramePresentationDirty::INSPECTION));
    }

    #[test]
    fn active_settlement_refresh_condition_requires_selection_dirty_after_initial_frame() {
        let mut world = World::new();
        world.insert_resource(gameplay_read_model::UiFrameReadModel::default());
        let mut state = SystemState::<(
            Res<gameplay_read_model::UiFrameReadModel>,
            gameplay_read_model::ActiveSettlementSelectionDirtyQueries,
        )>::new(&mut world);

        {
            let (frame, dirty) = state.get_mut(&mut world);
            assert!(should_refresh_active_settlement_context(frame, dirty));
        }
        state.apply(&mut world);
        world.clear_trackers();

        {
            let (frame, dirty) = state.get_mut(&mut world);
            assert!(!should_refresh_active_settlement_context(frame, dirty));
        }
        state.apply(&mut world);

        world.spawn(crate::gameplay::settlement::PlayerControlledSettlement);

        let (frame, dirty) = state.get_mut(&mut world);
        assert!(should_refresh_active_settlement_context(frame, dirty));
    }
}
