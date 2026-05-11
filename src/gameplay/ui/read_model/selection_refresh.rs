use super::*;

pub(super) const DESCRIPTOR: UiProjectionRefreshFeatureDescriptor =
    UiProjectionRefreshFeatureDescriptor {
        lane: UiProjectionRefreshLane::SELECTION,
        extend_refresh_lanes,
        extend_plan_for_forced_lane: None,
    };

pub(super) fn extend_refresh_lanes(
    summary: &gameplay_read_model::UiFrameRefreshSummary,
    lanes: &mut UiProjectionRefreshLane,
) {
    if summary.selected_inspection_changed {
        lanes.insert(UiProjectionRefreshLane::SELECTION);
    }
}

pub(super) fn projection_dirty(plan_state: Res<UiProjectionRefreshPlanState>) -> bool {
    plan_state
        .lanes
        .contains(UiProjectionRefreshLane::SELECTION)
}

pub(super) fn timed_refresh_ui_frame_projection(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    plan_state: Res<UiProjectionRefreshPlanState>,
    mut dirty: ResMut<UiFramePresentationDirty>,
    ui_frame: ResMut<gameplay_read_model::UiFrameReadModel>,
) {
    let _trace_span = profiling_trace_features_enabled()
        .then(|| tracing::info_span!("UiFrameReadModel.refresh_selection_projection").entered());
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope =
        ui_frame_read_model_perf_scope(perf_collector, "refresh_ui_frame_selection_projection");
    let summary =
        gameplay_read_model::refresh_ui_frame_selection_projection(&plan_state.plan, ui_frame);
    merge_ui_frame_presentation_dirty(&mut dirty, summary);
    record_ui_frame_refresh_summary(perf_collector, summary);
}
