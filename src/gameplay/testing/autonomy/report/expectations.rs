use super::{AutonomySignal, SettlementAutonomyReport};
use crate::prelude::*;

#[derive(Clone, Copy)]
pub struct SettlementAutonomyExpectations<'a> {
    pub(super) report: &'a SettlementAutonomyReport,
    pub(super) scenario: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettlementAutonomyExpectationPreset {
    GuidedFoodRestock,
    GuidedSoak,
    ProceduralOpeningStability,
    ProceduralLeanOpeningViability,
    SandboxFoodStability,
    SandboxFirstWinter,
    SandboxLiveHunt { completion_by_second: Option<u32> },
    SandboxExpansionPressure,
    SandboxForestLifecycleRecovery,
    SandboxSoak,
}

impl SettlementAutonomyExpectationPreset {
    const fn scenario(self) -> &'static str {
        match self {
            Self::GuidedFoodRestock => "guided opening",
            Self::GuidedSoak => "guided soak",
            Self::ProceduralOpeningStability | Self::ProceduralLeanOpeningViability => {
                "procedural opening"
            }
            Self::SandboxFoodStability
            | Self::SandboxFirstWinter
            | Self::SandboxLiveHunt { .. }
            | Self::SandboxExpansionPressure
            | Self::SandboxForestLifecycleRecovery => "sandbox",
            Self::SandboxSoak => "sandbox soak",
        }
    }

    #[track_caller]
    pub fn assert_matches(self, report: &SettlementAutonomyReport) {
        match self {
            Self::GuidedFoodRestock | Self::GuidedSoak => {
                let _ = report
                    .expectations(self.scenario())
                    .campfire_built()
                    .ready_food_in_storage()
                    .renewable_food_loop_health()
                    .stable_autonomy();
            }
            Self::ProceduralOpeningStability => {
                let _ = report
                    .expectations(self.scenario())
                    .renewable_food_harvested()
                    .stable_autonomy();
            }
            Self::ProceduralLeanOpeningViability => {
                let _ = report
                    .expectations(self.scenario())
                    .ready_food_in_storage()
                    .stable_autonomy();
            }
            Self::SandboxFoodStability => {
                let _ = report
                    .expectations(self.scenario())
                    .renewable_food_harvested()
                    .ready_food_in_storage()
                    .stable_autonomy();
            }
            Self::SandboxFirstWinter => {
                let _ = report
                    .expectations("sandbox winter")
                    .ready_food_in_storage()
                    .stable_autonomy()
                    .stable_reserve_available();
            }
            Self::SandboxLiveHunt {
                completion_by_second,
            } => {
                let _ = report
                    .expectations(self.scenario())
                    .live_hunt_availability(completion_by_second);
            }
            Self::SandboxExpansionPressure => {
                let _ = report.expectations(self.scenario()).expansion_pressure();
            }
            Self::SandboxForestLifecycleRecovery => {
                let _ = report
                    .expectations("sandbox forest lifecycle")
                    .forest_lifecycle_recovery();
            }
            Self::SandboxSoak => {
                let _ = report
                    .expectations(self.scenario())
                    .renewable_food_loop_health()
                    .live_hunt_availability(None)
                    .expansion_pressure();
            }
        }
    }
}

impl SettlementAutonomyExpectations<'_> {
    #[track_caller]
    pub fn campfire_built(self) -> Self {
        self.report.expect_signal(
            AutonomySignal::CampfireBuilt,
            &format!("{} never completed the seeded campfire", self.scenario),
        );
        self
    }

    #[track_caller]
    pub fn food_pipeline(self) -> Self {
        self.report.expect_signal(
            AutonomySignal::FoodRecipeCompleted,
            &format!("{} never completed food processing work", self.scenario),
        );
        self
    }

    #[track_caller]
    pub fn ready_food_in_storage(self) -> Self {
        self.report.expect_signal(
            AutonomySignal::ReadyFoodInStorage,
            &format!(
                "{} never stocked ready food in public storage",
                self.scenario
            ),
        );
        self
    }

    #[track_caller]
    pub fn renewable_food_loop_health(self) -> Self {
        self.report.expect_signal(
            AutonomySignal::RenewableFoodHarvested,
            &format!("{} never harvested renewable food", self.scenario),
        );
        self.report.expect_signal(
            AutonomySignal::RenewableFoodRegrew,
            &format!("{} never observed renewable food regrowth", self.scenario),
        );
        self
    }

    #[track_caller]
    pub fn renewable_food_harvested(self) -> Self {
        self.report.expect_signal(
            AutonomySignal::RenewableFoodHarvested,
            &format!("{} never harvested renewable food", self.scenario),
        );
        self
    }

    #[track_caller]
    pub fn stable_autonomy(self) -> Self {
        self.report.expect_signal(
            AutonomySignal::ActiveGatherOrHaulJob,
            &format!("{} never sustained a gather or haul loop", self.scenario),
        );
        self.report
            .expect_no_deaths(&format!("{} should stay stable while busy", self.scenario));
        self.report.expect_max_idle_deficit_streak(
            3,
            &format!("{} entered a silent idle-deficit stall", self.scenario),
        );
        self
    }

    #[track_caller]
    pub fn stable_reserve_available(self) -> Self {
        assert!(
            self.report.final_stable_food_owned > 0,
            "{}",
            self.report.failure_message(&format!(
                "{} exhausted stable reserves before the acceptance window ended",
                self.scenario
            ))
        );
        self
    }

    #[track_caller]
    pub fn expansion_pressure(self) -> Self {
        self.report.expect_signal(
            AutonomySignal::StonePressureReached,
            &format!(
                "{} never reached the distant stone pressure nodes",
                self.scenario
            ),
        );
        self.report.expect_peak_stone_pressure_nodes_at_least(
            1,
            &format!(
                "{} never kept a distant stone pressure node below its opening stock",
                self.scenario
            ),
        );
        self.report
            .expect_unfinished_sites_at_least(1, &format!("{} ran dry too quickly", self.scenario));
        self.report
            .expect_active_jobs_at_least(1, &format!("{} lost all active jobs", self.scenario));
        self
    }

    #[track_caller]
    pub fn forest_lifecycle_recovery(self) -> Self {
        self.report.expect_signal(
            AutonomySignal::ForestLifecycleRecoveryStarted,
            &format!(
                "{} never entered a recovering forest lifecycle stage",
                self.scenario
            ),
        );
        self.report.expect_signal(
            AutonomySignal::ForestLifecycleRecovered,
            &format!(
                "{} never returned a recovering forest lifecycle tree to maturity",
                self.scenario
            ),
        );
        self
    }

    #[track_caller]
    pub fn live_hunt_availability(self, completion_by_second: Option<u32>) -> Self {
        self.report.expect_signal(
            AutonomySignal::SpearAvailable,
            &format!("{} never produced or retained a spear", self.scenario),
        );
        match completion_by_second {
            Some(second) => self.report.expect_signal_by(
                AutonomySignal::HuntCompleted,
                second,
                &format!(
                    "{} hunt never resolved before second {second}",
                    self.scenario
                ),
            ),
            None => self.report.expect_signal(
                AutonomySignal::HuntCompleted,
                &format!("{} never completed a live hunt", self.scenario),
            ),
        }
        self.report.expect_peak_active_hunt_jobs_at_least(
            1,
            &format!("{} never opened a live hunt job", self.scenario),
        );
        assert_eq!(
            self.report
                .final_hunt_target_reservations
                .saturating_sub(self.report.final_active_hunt_jobs),
            0,
            "{}",
            self.report.failure_message(&format!(
                "{} left hunt-target reservations stranded",
                self.scenario
            ))
        );
        self
    }
}

#[cfg(test)]
mod tests {
    use super::super::SettlementAutonomyCounters;
    use super::*;

    #[test]
    fn autonomy_expectation_bundle_reuses_common_probe_milestones() {
        let observed_signal_seconds = BTreeMap::from([
            (AutonomySignal::CampfireBuilt, 6),
            (AutonomySignal::ActiveGatherOrHaulJob, 8),
            (AutonomySignal::FoodRecipeCompleted, 12),
            (AutonomySignal::ReadyFoodInStorage, 18),
            (AutonomySignal::RenewableFoodHarvested, 24),
            (AutonomySignal::RenewableFoodRegrew, 36),
            (AutonomySignal::StonePressureReached, 40),
            (AutonomySignal::SpearAvailable, 42),
            (AutonomySignal::HuntCompleted, 54),
            (AutonomySignal::ForestLifecycleRecoveryStarted, 10),
            (AutonomySignal::ForestLifecycleRecovered, 52),
        ]);
        let report = SettlementAutonomyReport {
            observed_signals: observed_signal_seconds.keys().copied().collect(),
            observed_signal_seconds,
            max_consecutive_idle_deficit_seconds: 2,
            final_active_hunt_jobs: 1,
            final_stable_food_owned: 2,
            final_unfinished_sites: 2,
            final_non_terminal_jobs: 3,
            final_hunt_target_reservations: 1,
            counters: SettlementAutonomyCounters {
                peak_active_hunt_jobs: 1,
                peak_stone_pressure_nodes_reached: 1,
                ..SettlementAutonomyCounters::default()
            },
            ..SettlementAutonomyReport::default()
        };

        SettlementAutonomyExpectationPreset::GuidedSoak.assert_matches(&report);
        SettlementAutonomyExpectationPreset::ProceduralOpeningStability.assert_matches(&report);
        SettlementAutonomyExpectationPreset::SandboxFoodStability.assert_matches(&report);
        SettlementAutonomyExpectationPreset::SandboxFirstWinter.assert_matches(&report);
        SettlementAutonomyExpectationPreset::SandboxExpansionPressure.assert_matches(&report);
        SettlementAutonomyExpectationPreset::SandboxLiveHunt {
            completion_by_second: Some(60),
        }
        .assert_matches(&report);
        SettlementAutonomyExpectationPreset::SandboxForestLifecycleRecovery.assert_matches(&report);
    }

    #[test]
    fn sandbox_first_winter_expectation_allows_dormant_food_sources_without_regrowth() {
        let observed_signal_seconds = BTreeMap::from([
            (AutonomySignal::ActiveGatherOrHaulJob, 8),
            (AutonomySignal::ReadyFoodInStorage, 18),
            (AutonomySignal::RenewableFoodHarvested, 24),
        ]);
        let report = SettlementAutonomyReport {
            observed_signals: observed_signal_seconds.keys().copied().collect(),
            observed_signal_seconds,
            max_consecutive_idle_deficit_seconds: 2,
            final_stable_food_owned: 2,
            ..SettlementAutonomyReport::default()
        };

        SettlementAutonomyExpectationPreset::SandboxFirstWinter.assert_matches(&report);
    }

    #[test]
    fn sandbox_food_stability_expectation_allows_opening_harvest_without_regrowth() {
        let observed_signal_seconds = BTreeMap::from([
            (AutonomySignal::ActiveGatherOrHaulJob, 8),
            (AutonomySignal::ReadyFoodInStorage, 18),
            (AutonomySignal::RenewableFoodHarvested, 24),
        ]);
        let report = SettlementAutonomyReport {
            observed_signals: observed_signal_seconds.keys().copied().collect(),
            observed_signal_seconds,
            max_consecutive_idle_deficit_seconds: 2,
            ..SettlementAutonomyReport::default()
        };

        SettlementAutonomyExpectationPreset::SandboxFoodStability.assert_matches(&report);
    }
}
