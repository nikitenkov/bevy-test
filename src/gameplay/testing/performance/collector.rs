use std::cell::RefCell;

use std::sync::MutexGuard;
use std::time::{Duration, Instant};

use bevy::log::LogPlugin;

use super::artifact::{PerfMetricGroupArtifact, PerfTimingSummary};
use crate::prelude::*;

thread_local! {
    static ACTIVE_PERFORMANCE_COLLECTOR: RefCell<Option<PerformanceCollector>> = const {
        RefCell::new(None)
    };
}

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PerformanceCollectionConfig {
    pub enabled: bool,
}

#[derive(Resource, Debug, Clone)]
pub struct AppPerformanceCollector(pub PerformanceCollector);

impl PerformanceCollectionConfig {
    pub const fn enabled() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PerformanceCollector {
    state: Arc<Mutex<PerformanceCollectorState>>,
}

impl PerformanceCollector {
    pub fn activate(&self) -> ActivePerformanceCollector {
        let previous =
            ACTIVE_PERFORMANCE_COLLECTOR.with(|active| active.borrow_mut().replace(self.clone()));
        ActivePerformanceCollector { previous }
    }

    pub fn snapshot(&self) -> Vec<PerfMetricGroupArtifact> {
        self.state()
            .groups
            .iter()
            .map(|(name, group)| PerfMetricGroupArtifact {
                name: name.clone(),
                counters: group.counters.clone(),
                timings: group.timings.clone(),
            })
            .collect()
    }

    fn state(&self) -> MutexGuard<'_, PerformanceCollectorState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn record_counter(&self, group: &str, counter: &str, amount: u64) {
        let mut state = self.state();
        let counter_total = state
            .groups
            .entry(group.to_string())
            .or_default()
            .counters
            .entry(counter.to_string())
            .or_default();
        *counter_total = counter_total.saturating_add(amount);
    }

    pub fn increment_counter(&self, group: &str, counter: &str) {
        self.record_counter(group, counter, 1);
    }

    pub fn record_duration(&self, group: &str, name: &str, duration: Duration) {
        self.record_timing(group, name, duration);
    }

    fn record_timing(&self, group: &str, name: &str, duration: Duration) {
        let duration_ns = duration.as_nanos().min(u128::from(u64::MAX)) as u64;
        let mut state = self.state();
        let timing = state
            .groups
            .entry(group.to_string())
            .or_default()
            .timings
            .entry(name.to_string())
            .or_default();
        timing.count = timing.count.saturating_add(1);
        timing.total_ns = timing.total_ns.saturating_add(duration_ns);
        timing.max_ns = timing.max_ns.max(duration_ns);
    }
}

#[derive(Debug, Default)]
struct PerformanceCollectorState {
    groups: BTreeMap<String, PerformanceMetricGroupState>,
}

#[derive(Debug, Default)]
struct PerformanceMetricGroupState {
    counters: BTreeMap<String, u64>,
    timings: BTreeMap<String, PerfTimingSummary>,
}

pub struct ActivePerformanceCollector {
    previous: Option<PerformanceCollector>,
}

impl Drop for ActivePerformanceCollector {
    fn drop(&mut self) {
        let previous = self.previous.take();
        ACTIVE_PERFORMANCE_COLLECTOR.with(|active| {
            *active.borrow_mut() = previous;
        });
    }
}

/// Inserts the opt-in Bevy resource that marks a workload as performance-instrumented.
///
/// Gameplay systems that need to skip expensive pre-instrumentation work should read this as
/// `Option<Res<PerformanceCollectionConfig>>` so normal gameplay and ordinary tests stay on the
/// cheap path when perf collection is not installed. Simple metric calls can skip the resource
/// check because the recording helpers are already no-ops when there is no active collector.
/// When installation happens while a perf run is active, the current collector is also bound into
/// the app as `AppPerformanceCollector` so worker-thread systems can emit metrics explicitly.
pub fn install_performance_collection(app: &mut App) {
    if profiling_trace_features_enabled() && !app.is_plugin_added::<LogPlugin>() {
        app.add_plugins(LogPlugin::default());
    }
    app.insert_resource(PerformanceCollectionConfig::enabled());
    if let Some(collector) = active_collector() {
        app.insert_resource(AppPerformanceCollector(collector));
    }
    super::phase_timing::install_phase_timing(app);
}

pub fn record_perf_counter(group: &str, counter: &str, amount: u64) {
    with_active_collector(|collector| collector.record_counter(group, counter, amount));
}

pub fn increment_perf_counter(group: &str, counter: &str) {
    record_perf_counter(group, counter, 1);
}

#[must_use]
pub struct PerfTimingScope {
    collector: Option<PerformanceCollector>,
    group: String,
    name: String,
    started_at: Option<Instant>,
    _trace_span: Option<tracing::span::EnteredSpan>,
}

impl PerfTimingScope {
    pub fn start(group: &str, name: &str) -> Self {
        Self::start_with_owned_collector(active_collector(), group, name)
    }

    pub fn start_with_collector(
        collector: Option<&PerformanceCollector>,
        group: &str,
        name: &str,
    ) -> Self {
        Self::start_with_owned_collector(collector.cloned(), group, name)
    }

    fn start_with_owned_collector(
        collector: Option<PerformanceCollector>,
        group: &str,
        name: &str,
    ) -> Self {
        let trace_span = enter_perf_timing_trace_span(group, name);
        if collector.is_none() && trace_span.is_none() {
            return Self {
                collector: None,
                group: String::new(),
                name: String::new(),
                started_at: None,
                _trace_span: None,
            };
        }

        Self {
            started_at: collector.as_ref().map(|_| Instant::now()),
            collector,
            group: group.to_string(),
            name: name.to_string(),
            _trace_span: trace_span,
        }
    }
}

impl Drop for PerfTimingScope {
    fn drop(&mut self) {
        let (Some(collector), Some(started_at)) = (&self.collector, self.started_at) else {
            return;
        };
        collector.record_timing(&self.group, &self.name, started_at.elapsed());
    }
}

fn enter_perf_timing_trace_span(group: &str, name: &str) -> Option<tracing::span::EnteredSpan> {
    if !profiling_trace_features_enabled() {
        return None;
    }

    named_perf_timing_trace_span(group, name).or_else(|| {
        Some(
            tracing::info_span!(
                "perf_timing",
                metric_scope = tracing::field::display(format_args!("{group}.{name}")),
                metric_group = %group,
                metric_name = %name,
            )
            .entered(),
        )
    })
}

fn named_perf_timing_trace_span(group: &str, name: &str) -> Option<tracing::span::EnteredSpan> {
    match (group, name) {
        ("AiPlanning", "queue_activity_plan_dispatch") => Some(
            tracing::info_span!(
                "AiPlanning.queue_activity_plan_dispatch",
                metric_scope = tracing::field::display(format_args!("{group}.{name}")),
                metric_group = %group,
                metric_name = %name,
            )
            .entered(),
        ),
        ("AiPlanning", "activity_plan_dispatch_command_apply") => Some(
            tracing::info_span!(
                "AiPlanning.ActivityPlanDispatchCommand.apply",
                metric_scope = tracing::field::display(format_args!("{group}.{name}")),
                metric_group = %group,
                metric_name = %name,
            )
            .entered(),
        ),
        ("AiPlanning", "deferred_activity_plan_materialize") => Some(
            tracing::info_span!(
                "AiPlanning.DeferredActivityPlan.materialize",
                metric_scope = tracing::field::display(format_args!("{group}.{name}")),
                metric_group = %group,
                metric_name = %name,
            )
            .entered(),
        ),
        ("AiReservations", "pending_reservation_batch_materialize") => Some(
            tracing::info_span!(
                "AiReservations.PendingReservationBatch.materialize",
                metric_scope = tracing::field::display(format_args!("{group}.{name}")),
                metric_group = %group,
                metric_name = %name,
            )
            .entered(),
        ),
        ("AiReservations", "reserve_plan_requests") => Some(
            tracing::info_span!(
                "AiReservations.reserve_plan_requests",
                metric_scope = tracing::field::display(format_args!("{group}.{name}")),
                metric_group = %group,
                metric_name = %name,
            )
            .entered(),
        ),
        ("AiReservations", "try_create_reservations") => Some(
            tracing::info_span!(
                "AiReservations.try_create_reservations",
                metric_scope = tracing::field::display(format_args!("{group}.{name}")),
                metric_group = %group,
                metric_name = %name,
            )
            .entered(),
        ),
        ("AiReservations", "reservation_validation_query_state_init") => Some(
            tracing::info_span!(
                "AiReservations.ReservationValidationQueries.init_state",
                metric_scope = tracing::field::display(format_args!("{group}.{name}")),
                metric_group = %group,
                metric_name = %name,
            )
            .entered(),
        ),
        ("AiReservations", "reservation_validation_harvest_query_state_init") => Some(
            tracing::info_span!(
                "AiReservations.HarvestReservationValidationQueries.init_state",
                metric_scope = tracing::field::display(format_args!("{group}.{name}")),
                metric_group = %group,
                metric_name = %name,
            )
            .entered(),
        ),
        ("AiReservations", "reservation_validation_fauna_query_state_init") => Some(
            tracing::info_span!(
                "AiReservations.FaunaReservationValidationQueries.init_state",
                metric_scope = tracing::field::display(format_args!("{group}.{name}")),
                metric_group = %group,
                metric_name = %name,
            )
            .entered(),
        ),
        ("AiReservations", "reservation_validation_inventory_query_state_init") => Some(
            tracing::info_span!(
                "AiReservations.InventoryReservationValidationQueries.init_state",
                metric_scope = tracing::field::display(format_args!("{group}.{name}")),
                metric_group = %group,
                metric_name = %name,
            )
            .entered(),
        ),
        ("AiReservations", "reservation_validation_construction_query_state_init") => Some(
            tracing::info_span!(
                "AiReservations.ConstructionReservationValidationQueries.init_state",
                metric_scope = tracing::field::display(format_args!("{group}.{name}")),
                metric_group = %group,
                metric_name = %name,
            )
            .entered(),
        ),
        _ => None,
    }
}

pub const fn profiling_trace_features_enabled() -> bool {
    cfg!(any(
        feature = "profiling-tracy",
        feature = "profiling-trace-chrome"
    ))
}

fn active_collector() -> Option<PerformanceCollector> {
    ACTIVE_PERFORMANCE_COLLECTOR.with(|active| active.borrow().clone())
}

fn with_active_collector(record: impl FnOnce(&PerformanceCollector)) {
    if let Some(collector) = active_collector() {
        record(&collector);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collector_accumulates_named_counters_and_timings() {
        let collector = PerformanceCollector::default();
        let _active = collector.activate();

        record_perf_counter("navigation", "replans", 2);
        increment_perf_counter("navigation", "replans");
        {
            let _scope = PerfTimingScope::start("navigation", "pathfinding");
        }
        {
            let _scope = PerfTimingScope::start("navigation", "pathfinding");
        }

        let snapshot = collector.snapshot();
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].name, "navigation");
        assert_eq!(snapshot[0].counters["replans"], 3);
        assert_eq!(snapshot[0].timings["pathfinding"].count, 2);
    }

    #[test]
    fn collector_helpers_are_noops_without_an_active_session() {
        record_perf_counter("jobs", "refreshes", 1);
        increment_perf_counter("jobs", "refreshes");
        let _scope = PerfTimingScope::start("jobs", "rebuild");
    }

    #[test]
    fn app_installation_marks_performance_collection_as_enabled() {
        let mut app = App::new();

        install_performance_collection(&mut app);

        assert_eq!(
            app.world().resource::<PerformanceCollectionConfig>(),
            &PerformanceCollectionConfig::enabled()
        );
    }

    #[test]
    fn app_installation_binds_the_active_collector_for_system_access() {
        let mut app = App::new();
        let collector = PerformanceCollector::default();
        let _active = collector.activate();

        install_performance_collection(&mut app);

        app.world()
            .resource::<AppPerformanceCollector>()
            .0
            .increment_counter("test", "bound");
        let snapshot = collector.snapshot();
        assert_eq!(snapshot[0].counters["bound"], 1);
    }
}
