use super::support::*;
use crate::gameplay::presentation::runtime::{PresentationRuntimePlugin, PresentationSyncSet};
use crate::gameplay::testing::performance::{PerformanceCollector, install_performance_collection};
use crate::gameplay::ui::ResourceIconRegistry;
use crate::gameplay::ui::UiAuthoredDataBootstrapStatus;
use crate::gameplay::ui::UiRuntimeEnvironmentPlugin;
use crate::gameplay::ui::authored_data::UiAuthoredDataInstalledResources;
use crate::gameplay::ui::authored_data::testing::{
    MAX_UI_AUTHORED_DATA_BOOTSTRAP_UPDATES, wait_for_ui_authored_data_ready,
};
use crate::gameplay::ui::authored_data::{
    UiAuthoredDataBootstrapError, UiAuthoredDataPlugin, test_ui_authored_data,
};
use crate::gameplay::ui::geometry::{UiChromeGeometry, UiEdgeScrollMargin, UiPlayViewportGeometry};
use crate::gameplay::ui::hud::{ManagementWidgetFamilyRegistry, UiSurfaceCatalog};

#[derive(Resource, Debug, Default, PartialEq, Eq)]
struct UiPhaseTrace(Vec<&'static str>);

fn record_interactions(mut trace: ResMut<UiPhaseTrace>) {
    trace.0.push("interactions");
}

fn record_presentation_sync(mut trace: ResMut<UiPhaseTrace>) {
    trace.0.push("presentation_sync");
}

fn record_projection_refresh(mut trace: ResMut<UiPhaseTrace>) {
    trace.0.push("projection_refresh");
}

fn record_widget_sync(mut trace: ResMut<UiPhaseTrace>) {
    trace.0.push("widget_sync");
}

#[test]
fn ui_plugin_composes_subplugins_and_initializes_root_resources() {
    let mut app = gameplay_test_app();

    assert!(app.is_plugin_added::<UiPlugin>());
    assert!(app.is_plugin_added::<UiAuthoredDataPlugin>());
    assert!(app.is_plugin_added::<UiRuntimeEnvironmentPlugin>());
    assert!(app.is_plugin_added::<super::super::camera::UiCameraPlugin>());
    assert!(app.is_plugin_added::<super::super::hud::UiHudPlugin>());
    assert!(app.is_plugin_added::<super::super::inspection::UiInspectionPlugin>());
    assert!(app.is_plugin_added::<super::super::read_model::UiFrameReadModelPlugin>());
    assert!(app.is_plugin_added::<PresentationRuntimePlugin>());
    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Loading
    );

    assert!(app.world().contains_resource::<ButtonInput<KeyCode>>());
    assert!(app.world().contains_resource::<ButtonInput<MouseButton>>());
    assert!(app.world().contains_resource::<AccumulatedMouseMotion>());
    assert!(app.world().contains_resource::<Time<Virtual>>());
    assert!(app.world().contains_resource::<UiState>());
    assert!(app.world().contains_resource::<UiInputCapture>());
    assert!(
        app.world()
            .contains_resource::<State<BuildPlacementState>>()
    );
    assert!(
        app.world()
            .contains_resource::<State<FieldDesignationState>>()
    );
    assert!(app.world().contains_resource::<ManagementPanelState>());
    assert!(app.world().contains_resource::<UiChromeGeometry>());
    assert!(app.world().contains_resource::<UiPlayViewportGeometry>());
    assert!(app.world().contains_resource::<UiEdgeScrollMargin>());
    assert!(
        app.world()
            .contains_resource::<ManagementWidgetFamilyRegistry>()
    );
    assert!(app.world().contains_resource::<UiFrameReadModel>());

    wait_for_ui_authored_data_ready(&mut app);

    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Ready
    );
    assert!(app.world().contains_resource::<ResourceIconRegistry>());
    assert!(app.world().contains_resource::<UiTheme>());
    assert!(app.world().contains_resource::<UiCameraTuning>());
    assert!(app.world().contains_resource::<ManagementPanelRegistry>());
    assert!(app.world().contains_resource::<UiSurfaceCatalog>());
}

#[test]
fn ui_plugin_keeps_ui_phase_sets_gated_until_authored_data_is_ready() {
    let mut app = gameplay_test_app();
    app.init_resource::<UiPhaseTrace>().add_systems(
        Update,
        (
            record_interactions.in_set(super::super::UiPhaseSet::Interactions),
            record_presentation_sync.in_set(PresentationSyncSet),
            record_projection_refresh.in_set(super::super::UiPhaseSet::ProjectionRefresh),
            record_widget_sync.in_set(super::super::UiPhaseSet::WidgetSync),
        ),
    );

    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Loading
    );

    for _ in 0..MAX_UI_AUTHORED_DATA_BOOTSTRAP_UPDATES {
        app.world_mut().resource_mut::<UiPhaseTrace>().0.clear();
        app.update();

        match app.world().resource::<UiAuthoredDataBootstrapStatus>() {
            UiAuthoredDataBootstrapStatus::Loading => {
                assert!(
                    app.world().resource::<UiPhaseTrace>().0.is_empty(),
                    "ui phase systems should stay gated while authored data is still loading"
                );
            }
            UiAuthoredDataBootstrapStatus::Ready => break,
            UiAuthoredDataBootstrapStatus::Failed(error) => {
                panic!("ui authored data bootstrap unexpectedly failed: {error}");
            }
        }
    }

    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Ready
    );
    assert!(!app.world().contains_resource::<PlaceholderAssets>());

    app.world_mut().resource_mut::<UiPhaseTrace>().0.clear();
    app.update();

    assert_eq!(
        app.world().resource::<UiPhaseTrace>().0.as_slice(),
        ["interactions", "projection_refresh", "widget_sync"]
    );
}

#[test]
fn ui_plugin_records_presentation_subphase_timings() {
    let mut app = gameplay_test_app();
    wait_for_ui_authored_data_ready(&mut app);

    app.world_mut().spawn((
        crate::gameplay::settlement::Citizen,
        crate::gameplay::presentation::runtime::animation::WalkerPresentation,
        crate::gameplay::ai::LifeState::Alive,
        crate::gameplay::ai::PhysicalPosition(Vec2::ZERO),
        crate::gameplay::ai::PreviousPhysicalPosition(Vec2::ZERO),
        crate::gameplay::presentation::runtime::animation::CitizenAnimationContext::default(),
        crate::gameplay::economy::Inventory::default(),
    ));

    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();
    install_performance_collection(&mut app);

    app.update();

    let snapshot = collector.snapshot();

    let ui_phase_group = snapshot
        .iter()
        .find(|group| group.name == "UiPhaseSet")
        .expect("ui phase timings should be recorded");
    assert_eq!(ui_phase_group.timings["Interactions"].count, 1);
    assert_eq!(ui_phase_group.timings["ProjectionRefresh"].count, 1);
    assert_eq!(ui_phase_group.timings["WidgetSync"].count, 1);

    let animation_group = snapshot
        .iter()
        .find(|group| group.name == "PresentationAnimationSync")
        .expect("animation sync timings should be recorded");
    assert_eq!(
        animation_group.timings["sync_walker_animation_states"].count,
        1
    );
    assert_eq!(
        animation_group.timings["sync_citizen_animation_states"].count,
        1
    );
    assert_eq!(
        animation_group.timings["sync_citizen_presentation_states"].count,
        1
    );

    // Camera update is gated on active input; this test frame has no keyboard or mouse input.
    let camera_update_count = snapshot
        .iter()
        .find(|group| group.name == "UiCamera")
        .and_then(|g| g.timings.get("update_rts_camera"))
        .map_or(0, |t| t.count);
    assert_eq!(
        camera_update_count, 0,
        "camera update should be skipped when no camera input is active"
    );

    let read_model_group = snapshot
        .iter()
        .find(|group| group.name == "UiFrameReadModel")
        .expect("ui read-model timings should be recorded");
    assert!(
        read_model_group
            .timings
            .get("refresh_ui_frame_active_settlement_context")
            .map_or(0, |timing| timing.count)
            <= 1
    );
    let projection_refresh_runs: u64 = [
        "refresh_ui_frame_selection_projection",
        "refresh_ui_frame_inspection_projection",
        "refresh_ui_frame_settlement_hud_projection",
    ]
    .into_iter()
    .map(|timing| {
        read_model_group
            .timings
            .get(timing)
            .map_or(0, |timing| timing.count)
    })
    .sum();
    assert!(projection_refresh_runs <= 1);
}

#[test]
fn ui_plugin_stops_composition_after_authored_data_failure() {
    let mut app = App::new();
    app.insert_resource(test_ui_authored_data().theme);

    app.add_plugins(UiPlugin);

    assert!(app.is_plugin_added::<UiPlugin>());
    assert!(app.is_plugin_added::<UiAuthoredDataPlugin>());
    assert!(!app.is_plugin_added::<UiRuntimeEnvironmentPlugin>());
    assert!(!app.is_plugin_added::<super::super::camera::UiCameraPlugin>());
    assert!(!app.is_plugin_added::<super::super::hud::UiHudPlugin>());
    assert!(!app.is_plugin_added::<super::super::inspection::UiInspectionPlugin>());
    assert!(!app.is_plugin_added::<super::super::read_model::UiFrameReadModelPlugin>());
    assert!(!app.is_plugin_added::<PresentationRuntimePlugin>());
    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Failed(
            UiAuthoredDataBootstrapError::InvalidInstalledState {
                installed: UiAuthoredDataInstalledResources::UI_THEME,
            }
        )
    );
    assert!(!app.world().contains_resource::<UiState>());
    assert!(!app.world().contains_resource::<UiInputCapture>());
    assert!(
        !app.world()
            .contains_resource::<State<BuildPlacementState>>()
    );
    assert!(
        !app.world()
            .contains_resource::<State<FieldDesignationState>>()
    );
    assert!(!app.world().contains_resource::<ManagementPanelState>());
    assert!(!app.world().contains_resource::<UiChromeGeometry>());
    assert!(!app.world().contains_resource::<UiPlayViewportGeometry>());
    assert!(!app.world().contains_resource::<UiEdgeScrollMargin>());
    assert!(!app.world().contains_resource::<UiFrameReadModel>());
}
