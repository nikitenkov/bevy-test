use super::*;

pub(super) const DESCRIPTOR: UiProjectionRefreshFeatureDescriptor =
    UiProjectionRefreshFeatureDescriptor {
        lane: UiProjectionRefreshLane::SETTLEMENT_HUD,
        extend_refresh_lanes,
        extend_plan_for_forced_lane: Some(extend_plan_for_forced_lane),
    };

pub(super) fn extend_refresh_lanes(
    summary: &gameplay_read_model::UiFrameRefreshSummary,
    lanes: &mut UiProjectionRefreshLane,
) {
    if summary.game_time_changed
        || summary.game_time_config_changed
        || summary.simulation_speed_changed
        || summary.harvest_sources_refreshed
        || summary.diagnostics_refreshed
        || summary.management_refreshed()
        || summary.hud_text_refreshed
    {
        lanes.insert(UiProjectionRefreshLane::SETTLEMENT_HUD);
    }
}

pub(super) fn extend_plan_for_forced_lane(plan: &mut gameplay_read_model::UiFrameRefreshPlan) {
    plan.summary.diagnostics_refreshed = true;
    plan.summary.management_actions_refreshed = true;
    plan.summary.management_values_refreshed = true;
    plan.summary.management_summaries_refreshed = true;
    plan.summary.hud_text_refreshed = true;
    plan.full_diagnostics_refresh = true;
}

pub(super) fn projection_dirty(plan_state: Res<UiProjectionRefreshPlanState>) -> bool {
    plan_state
        .lanes
        .contains(UiProjectionRefreshLane::SETTLEMENT_HUD)
}

pub(super) fn timed_refresh_ui_frame_projection(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    plan_state: Res<UiProjectionRefreshPlanState>,
    queries: gameplay_read_model::UiFrameReadModelQueries,
    mut dirty: ResMut<UiFramePresentationDirty>,
    ui_frame: ResMut<gameplay_read_model::UiFrameReadModel>,
) {
    let _trace_span = profiling_trace_features_enabled().then(|| {
        tracing::info_span!("UiFrameReadModel.refresh_settlement_hud_projection").entered()
    });
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ui_frame_read_model_perf_scope(
        perf_collector,
        "refresh_ui_frame_settlement_hud_projection",
    );
    let summary = gameplay_read_model::refresh_ui_frame_settlement_hud_projection(
        &plan_state.plan,
        queries,
        ui_frame,
    );
    merge_ui_frame_presentation_dirty(&mut dirty, summary);
    record_ui_frame_refresh_summary(perf_collector, summary);
}
