use super::AutonomyTraceEntry;
use crate::gameplay::ai::DeathReasonId;
use crate::gameplay::read_model::diagnostics::{BlockedJobFamilySummary, BlockedJobReasonSummary};
use crate::gameplay::testing::autonomy::trace::{
    AutonomyClaimedFieldWork, AutonomyFieldState, AutonomyJobCount, AutonomyPressureNodeStock,
    AutonomyProgressionTrace, AutonomyRenewableFoodStock, AutonomyResourceShortage,
};
use crate::gameplay::world::Season;
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AutonomySignal {
    CampfireBuilt,
    ReadyFoodInStorage,
    FoodRecipeCompleted,
    HarpoonAvailable,
    KnifeAvailable,
    SpearAvailable,
    HuntCompleted,
    StonePressureReached,
    RenewableFoodHarvested,
    RenewableFoodRegrew,
    ForestLifecycleRecoveryStarted,
    ForestLifecycleRecovered,
    ActiveGatherOrHaulJob,
    FieldPlowed,
    FieldSown,
    FieldTended,
    FieldHarvestReady,
    FieldHarvested,
    FieldSheavesStored,
    GrainThreshed,
}

impl AutonomySignal {
    pub const fn label(self) -> &'static str {
        match self {
            Self::CampfireBuilt => "campfire_built",
            Self::ReadyFoodInStorage => "ready_food_in_storage",
            Self::FoodRecipeCompleted => "food_recipe_completed",
            Self::HarpoonAvailable => "harpoon_available",
            Self::KnifeAvailable => "knife_available",
            Self::SpearAvailable => "spear_available",
            Self::HuntCompleted => "hunt_completed",
            Self::StonePressureReached => "stone_pressure_reached",
            Self::RenewableFoodHarvested => "renewable_food_harvested",
            Self::RenewableFoodRegrew => "renewable_food_regrew",
            Self::ForestLifecycleRecoveryStarted => "forest_lifecycle_recovery_started",
            Self::ForestLifecycleRecovered => "forest_lifecycle_recovered",
            Self::ActiveGatherOrHaulJob => "active_gather_or_haul_job",
            Self::FieldPlowed => "field_plowed",
            Self::FieldSown => "field_sown",
            Self::FieldTended => "field_tended",
            Self::FieldHarvestReady => "field_harvest_ready",
            Self::FieldHarvested => "field_harvested",
            Self::FieldSheavesStored => "field_sheaves_stored",
            Self::GrainThreshed => "grain_threshed",
        }
    }
}

pub const fn season_label(season: Season) -> &'static str {
    match season {
        Season::Spring => "spring",
        Season::Summer => "summer",
        Season::Autumn => "autumn",
        Season::Winter => "winter",
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SettlementAutonomyCounters {
    pub peak_unfinished_sites: usize,
    pub peak_non_terminal_jobs: usize,
    pub peak_busy_workers: usize,
    pub peak_active_reservations: usize,
    pub peak_active_hunt_jobs: usize,
    pub peak_hunt_target_reservations: usize,
    pub peak_carcass_nodes: usize,
    pub peak_stone_pressure_nodes_reached: usize,
    pub reservation_creations_total: usize,
    pub reservation_releases_total: usize,
    pub idle_deficit_windows: u32,
    pub peak_desired_field_jobs: usize,
    pub peak_seed_demand_recipe_runs: u32,
    pub peak_passive_unattended_workbench_slots: usize,
    pub peak_ready_to_unload_unattended_workbench_slots: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObservedMilestone {
    pub signal: AutonomySignal,
    pub second: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeInvariantFailure {
    pub second: u32,
    pub milestone: Option<ObservedMilestone>,
    pub violations: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutonomyProbeOptions {
    pub strict_runtime_invariants: bool,
}

impl Default for AutonomyProbeOptions {
    fn default() -> Self {
        Self {
            strict_runtime_invariants: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutonomyProbeStepObservation {
    pub second: u32,
    pub current_season: Season,
    pub signals: BTreeSet<AutonomySignal>,
    pub total_citizens: usize,
    pub alive_citizens: usize,
    pub citizen_move_targets: usize,
    pub citizen_routes: usize,
    pub ready_food_owned: u32,
    pub total_ready_food_owned: u32,
    pub ready_food_access_gap: u32,
    pub stranded_output_ready_owned: u32,
    pub pending_ready_to_unload_owned: u32,
    pub stable_food_owned: u32,
    pub potential_food_owned: u32,
    pub emergency_food_owned: u32,
    pub max_hunger: u32,
    pub starvation_deaths: usize,
    pub shortages: Vec<AutonomyResourceShortage>,
    pub unfinished_sites: usize,
    pub non_terminal_jobs: usize,
    pub open_jobs: usize,
    pub claimed_jobs: usize,
    pub blocked_jobs: usize,
    pub blocked_workstation_output_jobs: usize,
    pub suspended_jobs: usize,
    pub active_job_counts: Vec<AutonomyJobCount>,
    pub active_reservations: usize,
    pub reservation_creations: usize,
    pub reservation_releases: usize,
    pub active_hunt_jobs: usize,
    pub busy_workers: usize,
    pub claimed_non_recipe_jobs: usize,
    pub live_hunt_target_reservations: usize,
    pub remaining_huntable_wildlife: usize,
    pub carcass_nodes: usize,
    pub blocked_job_families: Vec<BlockedJobFamilySummary>,
    pub blocked_job_reasons: Vec<BlockedJobReasonSummary>,
    pub renewable_food_stock: Vec<AutonomyRenewableFoodStock>,
    pub stone_pressure_stock: Vec<AutonomyPressureNodeStock>,
    pub idle_deficit_streak: u32,
    pub stone_pressure_nodes_reached: usize,
    pub idle_deficit_window_started: bool,
    pub desired_field_jobs: usize,
    pub seed_demand_recipe_runs: u32,
    pub passive_unattended_workbench_slots: usize,
    pub ready_to_unload_unattended_workbench_slots: usize,
    pub active_unattended_workstation_workers: usize,
    pub field_states: Vec<AutonomyFieldState>,
    pub claimed_field_work: Vec<AutonomyClaimedFieldWork>,
    pub progression: Option<AutonomyProgressionTrace>,
}

#[derive(Default)]
pub struct SettlementAutonomyReport {
    pub diagnostic_label: Option<&'static str>,
    pub seconds_simulated: u32,
    pub observed_signals: BTreeSet<AutonomySignal>,
    pub observed_signal_seconds: BTreeMap<AutonomySignal, u32>,
    pub observed_season_seconds: BTreeMap<&'static str, Vec<u32>>,
    pub observed_progression_stage_seconds: BTreeMap<&'static str, Vec<u32>>,
    pub max_consecutive_idle_deficit_seconds: u32,
    pub final_ready_food_owned: u32,
    pub final_total_ready_food_owned: u32,
    pub final_ready_food_access_gap: u32,
    pub final_stable_food_owned: u32,
    pub final_potential_food_owned: u32,
    pub final_emergency_food_owned: u32,
    pub final_unfinished_sites: usize,
    pub final_non_terminal_jobs: usize,
    pub final_busy_workers: usize,
    pub final_active_hunt_jobs: usize,
    pub final_hunt_target_reservations: usize,
    pub final_remaining_huntable_wildlife: usize,
    pub final_carcass_nodes: usize,
    pub counters: SettlementAutonomyCounters,
    pub runtime_invariant_failure: Option<RuntimeInvariantFailure>,
    pub death_reasons: Vec<DeathReasonId>,
    pub trace: Vec<AutonomyTraceEntry>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::jobs::{JobBlocker, JobEndpoint, JobKind};
    use crate::gameplay::read_model::diagnostics::{
        BlockedJobFamilySummary, BlockedJobReasonSummary,
    };
    use crate::gameplay::testing::autonomy::trace::{
        AutonomyJobCount, AutonomyPressureNodeStock, AutonomyProgressionTrace,
        AutonomyRenewableFoodStock, AutonomyResourceShortage,
    };
    use crate::gameplay::world::Season;

    #[test]
    fn autonomy_signal_labels_remain_trace_stable() {
        let labels = [
            (AutonomySignal::CampfireBuilt, "campfire_built"),
            (AutonomySignal::ReadyFoodInStorage, "ready_food_in_storage"),
            (AutonomySignal::FoodRecipeCompleted, "food_recipe_completed"),
            (AutonomySignal::HarpoonAvailable, "harpoon_available"),
            (AutonomySignal::KnifeAvailable, "knife_available"),
            (AutonomySignal::SpearAvailable, "spear_available"),
            (AutonomySignal::HuntCompleted, "hunt_completed"),
            (
                AutonomySignal::StonePressureReached,
                "stone_pressure_reached",
            ),
            (
                AutonomySignal::RenewableFoodHarvested,
                "renewable_food_harvested",
            ),
            (AutonomySignal::RenewableFoodRegrew, "renewable_food_regrew"),
            (
                AutonomySignal::ForestLifecycleRecoveryStarted,
                "forest_lifecycle_recovery_started",
            ),
            (
                AutonomySignal::ForestLifecycleRecovered,
                "forest_lifecycle_recovered",
            ),
            (
                AutonomySignal::ActiveGatherOrHaulJob,
                "active_gather_or_haul_job",
            ),
            (AutonomySignal::FieldPlowed, "field_plowed"),
            (AutonomySignal::FieldSown, "field_sown"),
            (AutonomySignal::FieldTended, "field_tended"),
            (AutonomySignal::FieldHarvestReady, "field_harvest_ready"),
            (AutonomySignal::FieldHarvested, "field_harvested"),
            (AutonomySignal::FieldSheavesStored, "field_sheaves_stored"),
            (AutonomySignal::GrainThreshed, "grain_threshed"),
        ];

        for (signal, expected) in labels {
            assert_eq!(signal.label(), expected);
        }
    }

    #[test]
    fn record_step_observation_centralizes_report_state_updates() {
        let mut report = SettlementAutonomyReport::default();
        let observation = AutonomyProbeStepObservation {
            second: 7,
            current_season: Season::Spring,
            signals: BTreeSet::from([
                AutonomySignal::CampfireBuilt,
                AutonomySignal::RenewableFoodHarvested,
            ]),
            total_citizens: 3,
            alive_citizens: 2,
            citizen_move_targets: 1,
            citizen_routes: 1,
            ready_food_owned: 6,
            total_ready_food_owned: 9,
            ready_food_access_gap: 3,
            stranded_output_ready_owned: 2,
            pending_ready_to_unload_owned: 1,
            stable_food_owned: 2,
            potential_food_owned: 3,
            emergency_food_owned: 1,
            max_hunger: 94,
            starvation_deaths: 0,
            shortages: vec![AutonomyResourceShortage {
                resource: test_id("berries"),
                amount: 3,
            }],
            unfinished_sites: 5,
            non_terminal_jobs: 6,
            open_jobs: 2,
            claimed_jobs: 3,
            blocked_jobs: 1,
            blocked_workstation_output_jobs: 1,
            suspended_jobs: 0,
            active_job_counts: vec![AutonomyJobCount {
                kind: JobKind::Harvest,
                count: 4,
            }],
            active_reservations: 2,
            reservation_creations: 1,
            reservation_releases: 0,
            active_hunt_jobs: 1,
            busy_workers: 2,
            claimed_non_recipe_jobs: 2,
            live_hunt_target_reservations: 1,
            remaining_huntable_wildlife: 4,
            carcass_nodes: 1,
            blocked_job_families: vec![BlockedJobFamilySummary {
                kind: JobKind::Harvest,
                label: String::from("Harvest"),
                count: 1,
            }],
            blocked_job_reasons: vec![BlockedJobReasonSummary {
                blocker: JobBlocker::DestinationFull {
                    destination: JobEndpoint::AnyPublicStorage,
                },
                label: String::from("Destination full"),
                count: 1,
            }],
            renewable_food_stock: vec![AutonomyRenewableFoodStock {
                label: String::from("Fishing Spot"),
                remaining: 9,
            }],
            stone_pressure_stock: vec![AutonomyPressureNodeStock {
                label: String::from("Far Stone Outcrop"),
                remaining: 6,
            }],
            idle_deficit_streak: 2,
            stone_pressure_nodes_reached: 1,
            idle_deficit_window_started: true,
            desired_field_jobs: 4,
            seed_demand_recipe_runs: 2,
            passive_unattended_workbench_slots: 2,
            ready_to_unload_unattended_workbench_slots: 1,
            active_unattended_workstation_workers: 0,
            field_states: vec![],
            claimed_field_work: vec![],
            progression: Some(AutonomyProgressionTrace {
                completed_once: vec!["second_wave"],
                active_repeatable: vec![],
                newly_completed: vec!["second_wave"],
                newly_queued_sites: vec![],
                raised_targets: vec![],
            }),
        };

        report.record_step_observation(observation.clone());
        report.record_runtime_invariant_failure(7, vec![String::from("citizen without family")]);

        assert_eq!(
            report.observed_signal_seconds,
            BTreeMap::from([
                (AutonomySignal::CampfireBuilt, 7),
                (AutonomySignal::RenewableFoodHarvested, 7),
            ])
        );
        assert_eq!(
            report.observed_season_seconds,
            BTreeMap::from([("spring", vec![7])])
        );
        assert_eq!(
            report.observed_progression_stage_seconds,
            BTreeMap::from([("second_wave", vec![7])])
        );
        assert_eq!(report.max_consecutive_idle_deficit_seconds, 2);
        assert_eq!(report.final_ready_food_owned, 6);
        assert_eq!(report.final_total_ready_food_owned, 9);
        assert_eq!(report.final_ready_food_access_gap, 3);
        assert_eq!(report.final_stable_food_owned, 2);
        assert_eq!(report.final_potential_food_owned, 3);
        assert_eq!(report.final_emergency_food_owned, 1);
        assert_eq!(report.final_unfinished_sites, 5);
        assert_eq!(report.final_non_terminal_jobs, 6);
        assert_eq!(report.final_busy_workers, 2);
        assert_eq!(report.final_active_hunt_jobs, 1);
        assert_eq!(report.final_hunt_target_reservations, 1);
        assert_eq!(report.final_remaining_huntable_wildlife, 4);
        assert_eq!(report.final_carcass_nodes, 1);
        assert_eq!(
            report.trace[0].blocked_job_families,
            observation.blocked_job_families
        );
        assert_eq!(
            report.trace[0].blocked_job_reasons,
            observation.blocked_job_reasons
        );
        assert_eq!(report.counters.peak_unfinished_sites, 5);
        assert_eq!(report.counters.peak_non_terminal_jobs, 6);
        assert_eq!(report.counters.peak_busy_workers, 2);
        assert_eq!(report.counters.peak_active_reservations, 2);
        assert_eq!(report.counters.peak_active_hunt_jobs, 1);
        assert_eq!(report.counters.peak_hunt_target_reservations, 1);
        assert_eq!(report.counters.peak_carcass_nodes, 1);
        assert_eq!(report.counters.peak_stone_pressure_nodes_reached, 1);
        assert_eq!(report.counters.reservation_creations_total, 1);
        assert_eq!(report.counters.reservation_releases_total, 0);
        assert_eq!(report.counters.idle_deficit_windows, 1);
        assert_eq!(report.counters.peak_desired_field_jobs, 4);
        assert_eq!(report.counters.peak_seed_demand_recipe_runs, 2);
        assert_eq!(report.counters.peak_passive_unattended_workbench_slots, 2);
        assert_eq!(
            report
                .counters
                .peak_ready_to_unload_unattended_workbench_slots,
            1
        );
        assert_eq!(report.trace.len(), 1);
        assert_eq!(report.trace[0].second, 7);
        assert_eq!(report.trace[0].current_season, Season::Spring);
        assert_eq!(report.trace[0].signals, observation.signals);
        assert_eq!(report.trace[0].claimed_non_recipe_jobs, 2);
        assert_eq!(report.trace[0].total_ready_food_owned, 9);
        assert_eq!(report.trace[0].ready_food_access_gap, 3);
        assert_eq!(report.trace[0].stranded_output_ready_owned, 2);
        assert_eq!(report.trace[0].pending_ready_to_unload_owned, 1);
        assert_eq!(report.trace[0].max_hunger, 94);
        assert_eq!(report.trace[0].starvation_deaths, 0);
        assert_eq!(report.trace[0].blocked_workstation_output_jobs, 1);
        assert_eq!(report.trace[0].passive_unattended_workbench_slots, 2);
        assert_eq!(
            report.trace[0].ready_to_unload_unattended_workbench_slots,
            1
        );
        assert_eq!(report.trace[0].active_unattended_workstation_workers, 0);
        assert_eq!(
            report
                .runtime_invariant_failure
                .as_ref()
                .map(|failure| failure.milestone),
            Some(Some(ObservedMilestone {
                signal: AutonomySignal::RenewableFoodHarvested,
                second: 7,
            }))
        );
    }

    #[test]
    fn record_step_observation_tracks_output_only_ready_food_gap() {
        let mut report = SettlementAutonomyReport::default();
        report.record_step_observation(AutonomyProbeStepObservation {
            second: 3,
            current_season: Season::Spring,
            signals: BTreeSet::new(),
            total_citizens: 2,
            alive_citizens: 2,
            citizen_move_targets: 0,
            citizen_routes: 0,
            ready_food_owned: 0,
            total_ready_food_owned: 3,
            ready_food_access_gap: 3,
            stranded_output_ready_owned: 2,
            pending_ready_to_unload_owned: 1,
            stable_food_owned: 0,
            potential_food_owned: 0,
            emergency_food_owned: 0,
            max_hunger: 100,
            starvation_deaths: 0,
            shortages: Vec::new(),
            unfinished_sites: 0,
            non_terminal_jobs: 0,
            open_jobs: 0,
            claimed_jobs: 0,
            blocked_jobs: 0,
            blocked_workstation_output_jobs: 0,
            suspended_jobs: 0,
            active_job_counts: Vec::new(),
            active_reservations: 0,
            reservation_creations: 0,
            reservation_releases: 0,
            active_hunt_jobs: 0,
            busy_workers: 0,
            claimed_non_recipe_jobs: 0,
            live_hunt_target_reservations: 0,
            remaining_huntable_wildlife: 0,
            carcass_nodes: 0,
            blocked_job_families: Vec::new(),
            blocked_job_reasons: Vec::new(),
            renewable_food_stock: Vec::new(),
            stone_pressure_stock: Vec::new(),
            idle_deficit_streak: 0,
            stone_pressure_nodes_reached: 0,
            idle_deficit_window_started: false,
            desired_field_jobs: 0,
            seed_demand_recipe_runs: 0,
            passive_unattended_workbench_slots: 0,
            ready_to_unload_unattended_workbench_slots: 0,
            active_unattended_workstation_workers: 0,
            field_states: Vec::new(),
            claimed_field_work: Vec::new(),
            progression: None,
        });

        assert_eq!(report.final_ready_food_owned, 0);
        assert_eq!(report.final_total_ready_food_owned, 3);
        assert_eq!(report.final_ready_food_access_gap, 3);
        assert_eq!(report.trace[0].stranded_output_ready_owned, 2);
        assert_eq!(report.trace[0].pending_ready_to_unload_owned, 1);
        assert_eq!(report.trace[0].max_hunger, 100);
    }
}
