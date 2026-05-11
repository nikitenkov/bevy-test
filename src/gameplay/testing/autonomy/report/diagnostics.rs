use super::{
    AutonomySignal, AutonomyTraceEntry, ObservedMilestone, SettlementAutonomyReport,
    write_autonomy_trace_artifact,
};
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutonomyDiagnosticFocus {
    Stall,
    HuntProgress,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AutonomyDiagnosticExcerptBounds {
    start: usize,
    end: usize,
}

impl SettlementAutonomyReport {
    pub fn observed(&self, signal: AutonomySignal) -> bool {
        self.observed_signals.contains(&signal)
    }

    pub fn signal_seconds(&self, signal: AutonomySignal) -> Vec<u32> {
        self.trace
            .iter()
            .filter(|entry| entry.signals.contains(&signal))
            .map(|entry| entry.second)
            .collect()
    }

    pub fn observed_second(&self, signal: AutonomySignal) -> Option<u32> {
        self.observed_signal_seconds.get(&signal).copied()
    }

    pub fn progression_stage_seconds(&self, stage_id: &str) -> Option<&[u32]> {
        self.observed_progression_stage_seconds
            .get(stage_id)
            .map(Vec::as_slice)
    }

    #[track_caller]
    pub fn expect_progression_stage_seconds(
        &self,
        stage_id: &str,
        expected_seconds: &[u32],
        reason: &str,
    ) {
        let observed = self.progression_stage_seconds(stage_id).unwrap_or(&[]);
        assert_eq!(
            observed,
            expected_seconds,
            "{}",
            self.failure_message(&format!(
                "{reason}; observed progression seconds for `{stage_id}` were {:?}",
                observed
            ))
        );
    }

    pub fn latest_milestone(&self) -> Option<ObservedMilestone> {
        self.observed_signal_seconds
            .iter()
            .max_by_key(|(_signal, second)| **second)
            .map(|(signal, second)| ObservedMilestone {
                signal: *signal,
                second: *second,
            })
    }

    pub fn latest_milestone_before_or_at(&self, second: u32) -> Option<ObservedMilestone> {
        self.observed_signal_seconds
            .iter()
            .filter(|(_signal, observed_second)| **observed_second <= second)
            .max_by_key(|(_signal, observed_second)| **observed_second)
            .map(|(signal, observed_second)| ObservedMilestone {
                signal: *signal,
                second: *observed_second,
            })
    }

    pub fn failure_message(&self, reason: &str) -> String {
        self.failure_message_with_focus(reason, self.default_diagnostic_focus())
    }

    pub fn failure_message_missing_signal(&self, reason: &str, signal: AutonomySignal) -> String {
        let focus = if signal == AutonomySignal::HuntCompleted {
            AutonomyDiagnosticFocus::HuntProgress
        } else {
            self.default_diagnostic_focus()
        };
        self.failure_message_with_focus(reason, focus)
    }

    fn failure_message_with_focus(&self, reason: &str, focus: AutonomyDiagnosticFocus) -> String {
        let artifact_line = match self.write_diagnostic_artifact() {
            Ok(path) => format!("trace artifact: {}", path.display()),
            Err(error) => format!("trace artifact unavailable: {error}"),
        };
        let mut message = vec![reason.to_string()];
        if let Some(label) = self.diagnostic_label {
            message.push(format!("diagnostic_label: {label}"));
        }
        message.push(self.latest_milestone_summary());
        message.push(self.peak_counter_summary());
        message.push(format!("{:#?}", self.debug_with_focus(focus)));
        message.push(artifact_line);
        message.join("\n")
    }

    fn debug_with_focus(&self, focus: AutonomyDiagnosticFocus) -> FocusedAutonomyReport<'_> {
        FocusedAutonomyReport {
            report: self,
            focus,
        }
    }

    fn diagnostic_excerpt(&self, focus: AutonomyDiagnosticFocus) -> Vec<AutonomyTraceEntry> {
        let bounds = self.diagnostic_excerpt_bounds(focus);
        self.trace[bounds.start..bounds.end].to_vec()
    }

    fn default_diagnostic_focus(&self) -> AutonomyDiagnosticFocus {
        if self.max_consecutive_idle_deficit_seconds > 0 {
            AutonomyDiagnosticFocus::Stall
        } else {
            AutonomyDiagnosticFocus::End
        }
    }

    fn diagnostic_excerpt_bounds(
        &self,
        focus: AutonomyDiagnosticFocus,
    ) -> AutonomyDiagnosticExcerptBounds {
        if self.trace.is_empty() {
            return AutonomyDiagnosticExcerptBounds { start: 0, end: 0 };
        }

        match focus {
            AutonomyDiagnosticFocus::End => {
                let end = self.trace.len();
                AutonomyDiagnosticExcerptBounds {
                    start: end.saturating_sub(6),
                    end,
                }
            }
            AutonomyDiagnosticFocus::Stall => {
                if self.max_consecutive_idle_deficit_seconds == 0 {
                    let end = self.trace.len();
                    return AutonomyDiagnosticExcerptBounds {
                        start: end.saturating_sub(6),
                        end,
                    };
                }

                let idle_streak = usize::try_from(self.max_consecutive_idle_deficit_seconds)
                    .unwrap_or(self.trace.len());
                let end_of_stall = self
                    .trace
                    .iter()
                    .position(|entry| {
                        entry.idle_deficit_streak == self.max_consecutive_idle_deficit_seconds
                    })
                    .unwrap_or_else(|| self.trace.len().saturating_sub(1));
                let stall_start = end_of_stall.saturating_add(1).saturating_sub(idle_streak);
                let start = stall_start.saturating_sub(2);
                let end = end_of_stall.saturating_add(3).min(self.trace.len());
                AutonomyDiagnosticExcerptBounds { start, end }
            }
            AutonomyDiagnosticFocus::HuntProgress => {
                let focus_index = self
                    .trace
                    .iter()
                    .position(|entry| {
                        entry.active_hunt_jobs > 0
                            || entry.live_hunt_target_reservations > 0
                            || entry.carcass_nodes > 0
                    })
                    .unwrap_or_else(|| self.trace.len().saturating_sub(1));
                let start = focus_index.saturating_sub(3);
                let end = focus_index.saturating_add(5).min(self.trace.len());
                AutonomyDiagnosticExcerptBounds { start, end }
            }
        }
    }

    fn write_diagnostic_artifact(&self) -> std::io::Result<PathBuf> {
        write_autonomy_trace_artifact(self)
    }

    fn latest_milestone_summary(&self) -> String {
        self.latest_milestone().map_or_else(
            || String::from("latest_milestone: none"),
            |milestone| {
                format!(
                    "latest_milestone: {}@{}",
                    milestone.signal.label(),
                    milestone.second
                )
            },
        )
    }

    fn peak_counter_summary(&self) -> String {
        format!(
            "peak_counters: unfinished_sites={} non_terminal_jobs={} busy_workers={} reservations={} hunt_jobs={} hunt_target_reservations={} carcass_nodes={} stone_pressure_nodes={} idle_windows={}",
            self.counters.peak_unfinished_sites,
            self.counters.peak_non_terminal_jobs,
            self.counters.peak_busy_workers,
            self.counters.peak_active_reservations,
            self.counters.peak_active_hunt_jobs,
            self.counters.peak_hunt_target_reservations,
            self.counters.peak_carcass_nodes,
            self.counters.peak_stone_pressure_nodes_reached,
            self.counters.idle_deficit_windows,
        )
    }

    pub fn write_trace_artifact(&self) -> std::io::Result<PathBuf> {
        self.write_diagnostic_artifact()
    }

    pub fn emit_trace_artifact(&self) -> std::io::Result<PathBuf> {
        let path = self.write_trace_artifact()?;
        eprintln!("trace artifact: {}", path.display());
        Ok(path)
    }
}

struct FocusedAutonomyReport<'a> {
    report: &'a SettlementAutonomyReport,
    focus: AutonomyDiagnosticFocus,
}

impl fmt::Debug for FocusedAutonomyReport<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SettlementAutonomyReport")
            .field("seconds_simulated", &self.report.seconds_simulated)
            .field("observed_signals", &self.report.observed_signals)
            .field(
                "observed_signal_seconds",
                &self.report.observed_signal_seconds,
            )
            .field(
                "observed_progression_stage_seconds",
                &self.report.observed_progression_stage_seconds,
            )
            .field(
                "max_consecutive_idle_deficit_seconds",
                &self.report.max_consecutive_idle_deficit_seconds,
            )
            .field(
                "final_ready_food_owned",
                &self.report.final_ready_food_owned,
            )
            .field(
                "final_total_ready_food_owned",
                &self.report.final_total_ready_food_owned,
            )
            .field(
                "final_ready_food_access_gap",
                &self.report.final_ready_food_access_gap,
            )
            .field(
                "final_stable_food_owned",
                &self.report.final_stable_food_owned,
            )
            .field(
                "final_potential_food_owned",
                &self.report.final_potential_food_owned,
            )
            .field(
                "final_emergency_food_owned",
                &self.report.final_emergency_food_owned,
            )
            .field(
                "final_unfinished_sites",
                &self.report.final_unfinished_sites,
            )
            .field(
                "final_non_terminal_jobs",
                &self.report.final_non_terminal_jobs,
            )
            .field("final_busy_workers", &self.report.final_busy_workers)
            .field(
                "final_active_hunt_jobs",
                &self.report.final_active_hunt_jobs,
            )
            .field(
                "final_hunt_target_reservations",
                &self.report.final_hunt_target_reservations,
            )
            .field(
                "final_remaining_huntable_wildlife",
                &self.report.final_remaining_huntable_wildlife,
            )
            .field("final_carcass_nodes", &self.report.final_carcass_nodes)
            .field("counters", &self.report.counters)
            .field(
                "runtime_invariant_failure",
                &self.report.runtime_invariant_failure,
            )
            .field("death_reasons", &self.report.death_reasons)
            .field("trace", &self.report.diagnostic_excerpt(self.focus))
            .finish()
    }
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq)]
pub struct FoodWorkPlanningDiagnostics {
    pub planning: crate::gameplay::jobs::FoodWorkJobPlanningDiagnostics,
    pub open_job_stage: crate::gameplay::ai::SettlementOpenJobStageDiagnostics,
    pub food_diagnostics: Option<crate::gameplay::read_model::diagnostics::FoodDiagnostics>,
    pub blocked_job_reasons: Vec<String>,
}

#[cfg(test)]
pub fn collect_food_work_planning_diagnostics(
    app: &mut App,
    settlement: Entity,
) -> FoodWorkPlanningDiagnostics {
    let diagnostics =
        crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world(
            app.world_mut(),
            Some(settlement),
        );
    let food_diagnostics = diagnostics
        .economy
        .as_ref()
        .and_then(|economy| match &economy.food {
            crate::gameplay::read_model::diagnostics::SettlementFoodCoverageView::Coverage(
                food,
            ) => Some(food.clone()),
            crate::gameplay::read_model::diagnostics::SettlementFoodCoverageView::Unavailable => {
                None
            }
        });

    FoodWorkPlanningDiagnostics {
        planning: crate::gameplay::jobs::collect_food_work_job_planning_diagnostics(
            app.world_mut(),
            settlement,
        ),
        open_job_stage: crate::gameplay::ai::collect_open_job_stage_diagnostics(
            app.world_mut(),
            settlement,
        ),
        food_diagnostics,
        blocked_job_reasons: diagnostics
            .blocked_jobs
            .top_reasons
            .iter()
            .map(|reason| format!("{} x{}", reason.label, reason.count))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::SettlementAutonomyCounters;
    use super::*;

    #[test]
    fn autonomy_report_exposes_latest_milestones_and_counters() {
        let report = SettlementAutonomyReport {
            observed_signal_seconds: BTreeMap::from([
                (AutonomySignal::FoodRecipeCompleted, 12),
                (AutonomySignal::HuntCompleted, 24),
                (AutonomySignal::StonePressureReached, 36),
            ]),
            counters: SettlementAutonomyCounters {
                peak_active_hunt_jobs: 2,
                peak_stone_pressure_nodes_reached: 1,
                idle_deficit_windows: 1,
                ..SettlementAutonomyCounters::default()
            },
            ..SettlementAutonomyReport::default()
        };

        assert_eq!(
            report.latest_milestone(),
            Some(ObservedMilestone {
                signal: AutonomySignal::StonePressureReached,
                second: 36,
            })
        );
        assert_eq!(
            report.latest_milestone_before_or_at(20),
            Some(ObservedMilestone {
                signal: AutonomySignal::FoodRecipeCompleted,
                second: 12,
            })
        );
        report.expect_peak_active_hunt_jobs_at_least(1, "hunt activity should be recorded");
        report.expect_peak_stone_pressure_nodes_at_least(1, "stone pressure should be recorded");
        report.expect_idle_deficit_windows_at_most(1, "idle-deficit windows should be counted");
    }

    #[test]
    fn failure_messages_surface_labels_latest_milestones_and_peak_counters() {
        let report = SettlementAutonomyReport {
            diagnostic_label: Some("sandbox-medium-regression"),
            observed_signal_seconds: BTreeMap::from([(AutonomySignal::StonePressureReached, 36)]),
            counters: SettlementAutonomyCounters {
                peak_active_hunt_jobs: 2,
                peak_stone_pressure_nodes_reached: 1,
                idle_deficit_windows: 1,
                ..SettlementAutonomyCounters::default()
            },
            ..SettlementAutonomyReport::default()
        };

        let message = report.failure_message("sandbox lost all active jobs");
        let artifact_path = message
            .lines()
            .find_map(|line| line.strip_prefix("trace artifact: "))
            .expect("failure message should include an artifact path");

        assert!(message.contains("diagnostic_label: sandbox-medium-regression"));
        assert!(message.contains("latest_milestone: stone_pressure_reached@36"));
        assert!(message.contains("peak_counters: unfinished_sites=0 non_terminal_jobs=0 busy_workers=0 reservations=0 hunt_jobs=2 hunt_target_reservations=0 carcass_nodes=0 stone_pressure_nodes=1 idle_windows=1"));

        fs::remove_file(artifact_path).unwrap();
    }
}
