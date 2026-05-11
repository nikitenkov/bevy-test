use super::{AutonomySignal, SettlementAutonomyExpectationPreset, SettlementAutonomyExpectations};
use crate::gameplay::testing::autonomy::report::SettlementAutonomyReport;

impl SettlementAutonomyReport {
    pub const fn expectations<'a>(
        &'a self,
        scenario: &'a str,
    ) -> SettlementAutonomyExpectations<'a> {
        SettlementAutonomyExpectations {
            report: self,
            scenario,
        }
    }

    #[track_caller]
    pub fn expect_preset(&self, preset: SettlementAutonomyExpectationPreset) {
        preset.assert_matches(self);
    }

    #[track_caller]
    pub fn expect_signal(&self, signal: AutonomySignal, reason: &str) {
        assert!(
            self.observed(signal),
            "{}",
            self.failure_message_missing_signal(reason, signal)
        );
    }

    #[track_caller]
    pub fn expect_signal_by(&self, signal: AutonomySignal, second: u32, reason: &str) {
        assert!(
            self.observed_second(signal)
                .is_some_and(|observed_second| observed_second <= second),
            "{}",
            self.failure_message_missing_signal(reason, signal)
        );
    }

    #[track_caller]
    pub fn expect_unfinished_sites_at_least(&self, minimum: usize, reason: &str) {
        assert!(
            self.final_unfinished_sites >= minimum,
            "{}",
            self.failure_message(reason)
        );
    }

    #[track_caller]
    pub fn expect_active_jobs_at_least(&self, minimum: usize, reason: &str) {
        assert!(
            self.final_non_terminal_jobs >= minimum,
            "{}",
            self.failure_message(reason)
        );
    }

    #[track_caller]
    pub fn expect_no_deaths(&self, reason: &str) {
        assert_eq!(
            self.death_reasons.len(),
            0,
            "{}",
            self.failure_message(reason)
        );
    }

    #[track_caller]
    pub fn expect_max_idle_deficit_streak(&self, maximum: u32, reason: &str) {
        assert!(
            self.max_consecutive_idle_deficit_seconds <= maximum,
            "{}",
            self.failure_message(reason)
        );
    }

    #[track_caller]
    pub fn expect_peak_active_hunt_jobs_at_least(&self, minimum: usize, reason: &str) {
        assert!(
            self.counters.peak_active_hunt_jobs >= minimum,
            "{}",
            self.failure_message(reason)
        );
    }

    #[track_caller]
    pub fn expect_peak_stone_pressure_nodes_at_least(&self, minimum: usize, reason: &str) {
        assert!(
            self.counters.peak_stone_pressure_nodes_reached >= minimum,
            "{}",
            self.failure_message(reason)
        );
    }

    #[track_caller]
    pub fn expect_blocked_reason_label_seen(&self, label: &str, reason: &str) {
        assert!(
            self.trace.iter().any(|entry| {
                entry
                    .blocked_job_reasons
                    .iter()
                    .any(|blocked_reason| blocked_reason.label == label)
            }),
            "{}",
            self.failure_message(reason)
        );
    }

    #[track_caller]
    pub fn expect_busy_workers_while_blocked_by(&self, label: &str, reason: &str) {
        assert!(
            self.trace.iter().any(|entry| {
                entry.busy_workers > 0
                    && entry
                        .blocked_job_reasons
                        .iter()
                        .any(|blocked_reason| blocked_reason.label == label)
            }),
            "{}",
            self.failure_message(reason)
        );
    }

    #[track_caller]
    pub fn expect_idle_deficit_windows_at_most(&self, maximum: u32, reason: &str) {
        assert!(
            self.counters.idle_deficit_windows <= maximum,
            "{}",
            self.failure_message(reason)
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    use super::*;
    use crate::gameplay::jobs::{JobBlocker, JobEndpoint, JobKind};
    use crate::gameplay::read_model::diagnostics::{
        BlockedJobFamilySummary, BlockedJobReasonSummary,
    };
    use crate::gameplay::testing::autonomy::trace::AutonomyTraceEntry;

    fn report_with_blocked_reasons(
        blocked_job_reasons: Vec<BlockedJobReasonSummary>,
        busy_workers: usize,
    ) -> SettlementAutonomyReport {
        SettlementAutonomyReport {
            trace: vec![AutonomyTraceEntry {
                second: 1,
                current_season: crate::gameplay::world::Season::Spring,
                signals: BTreeSet::new(),
                total_citizens: 4,
                alive_citizens: 4,
                citizen_move_targets: 0,
                citizen_routes: 0,
                ready_food_owned: 4,
                total_ready_food_owned: 4,
                ready_food_access_gap: 0,
                stranded_output_ready_owned: 0,
                pending_ready_to_unload_owned: 0,
                stable_food_owned: 4,
                potential_food_owned: 0,
                emergency_food_owned: 0,
                max_hunger: 0,
                starvation_deaths: 0,
                shortages: Vec::new(),
                unfinished_sites: 1,
                non_terminal_jobs: 2,
                open_jobs: 1,
                claimed_jobs: 0,
                blocked_jobs: blocked_job_reasons.len(),
                blocked_workstation_output_jobs: 0,
                suspended_jobs: 0,
                active_job_counts: Vec::new(),
                active_reservations: 0,
                reservation_creations: 0,
                reservation_releases: 0,
                active_hunt_jobs: 0,
                busy_workers,
                claimed_non_recipe_jobs: 0,
                live_hunt_target_reservations: 0,
                remaining_huntable_wildlife: 0,
                carcass_nodes: 0,
                blocked_job_families: vec![BlockedJobFamilySummary {
                    kind: JobKind::Harvest,
                    label: String::from("Harvest"),
                    count: blocked_job_reasons.len(),
                }],
                blocked_job_reasons,
                renewable_food_stock: Vec::new(),
                stone_pressure_stock: Vec::new(),
                idle_deficit_streak: 0,
                desired_field_jobs: 0,
                seed_demand_recipe_runs: 0,
                passive_unattended_workbench_slots: 0,
                ready_to_unload_unattended_workbench_slots: 0,
                active_unattended_workstation_workers: 0,
                field_states: Vec::new(),
                claimed_field_work: Vec::new(),
                progression: None,
            }],
            ..SettlementAutonomyReport::default()
        }
    }

    #[test]
    fn blocked_reason_expectations_cover_missing_tool_and_regrowth_labels() {
        let report = report_with_blocked_reasons(
            vec![
                BlockedJobReasonSummary {
                    blocker: JobBlocker::MissingTool {
                        tool: test_id("stone_axe"),
                    },
                    label: String::from("Missing Stone Axe"),
                    count: 1,
                },
                BlockedJobReasonSummary {
                    blocker: JobBlocker::SourceRegrowing {
                        source: JobEndpoint::Entity(Entity::from_bits(42)),
                    },
                    label: String::from("Source regrowing"),
                    count: 1,
                },
            ],
            1,
        );

        report.expect_blocked_reason_label_seen(
            "Missing Stone Axe",
            "missing-tool blockers should be discoverable in probe traces",
        );
        report.expect_blocked_reason_label_seen(
            "Source regrowing",
            "regrowing blockers should be discoverable in probe traces",
        );
        report.expect_busy_workers_while_blocked_by(
            "Missing Stone Axe",
            "missing-tool blockers should still allow unrelated work to continue",
        );
    }

    #[test]
    fn blocked_reason_expectations_cover_destination_full_labels() {
        let report = report_with_blocked_reasons(
            vec![BlockedJobReasonSummary {
                blocker: JobBlocker::DestinationFull {
                    destination: JobEndpoint::AnyPublicStorage,
                },
                label: String::from("Destination full"),
                count: 1,
            }],
            2,
        );

        report.expect_blocked_reason_label_seen(
            "Destination full",
            "full-storage blockers should be discoverable in probe traces",
        );
        report.expect_busy_workers_while_blocked_by(
            "Destination full",
            "full-storage blockers should still allow unrelated work to continue",
        );
    }
}
