use super::data::season_label;
use super::{AutonomyProbeStepObservation, AutonomyTraceEntry, RuntimeInvariantFailure};
use crate::gameplay::testing::autonomy::report::SettlementAutonomyReport;

impl SettlementAutonomyReport {
    pub fn record_step_observation(&mut self, observation: AutonomyProbeStepObservation) {
        self.observed_signals
            .extend(observation.signals.iter().copied());
        for signal in &observation.signals {
            self.observed_signal_seconds
                .entry(*signal)
                .or_insert(observation.second);
        }
        if self.trace.last().map(|entry| entry.current_season) != Some(observation.current_season) {
            self.observed_season_seconds
                .entry(season_label(observation.current_season))
                .or_default()
                .push(observation.second);
        }
        if let Some(progression) = &observation.progression {
            for stage_id in &progression.newly_completed {
                self.observed_progression_stage_seconds
                    .entry(*stage_id)
                    .or_default()
                    .push(observation.second);
            }
        }

        self.max_consecutive_idle_deficit_seconds = self
            .max_consecutive_idle_deficit_seconds
            .max(observation.idle_deficit_streak);

        self.final_ready_food_owned = observation.ready_food_owned;
        self.final_total_ready_food_owned = observation.total_ready_food_owned;
        self.final_ready_food_access_gap = observation.ready_food_access_gap;
        self.final_stable_food_owned = observation.stable_food_owned;
        self.final_potential_food_owned = observation.potential_food_owned;
        self.final_emergency_food_owned = observation.emergency_food_owned;
        self.final_unfinished_sites = observation.unfinished_sites;
        self.final_non_terminal_jobs = observation.non_terminal_jobs;
        self.final_busy_workers = observation.busy_workers;
        self.final_active_hunt_jobs = observation.active_hunt_jobs;
        self.final_hunt_target_reservations = observation.live_hunt_target_reservations;
        self.final_remaining_huntable_wildlife = observation.remaining_huntable_wildlife;
        self.final_carcass_nodes = observation.carcass_nodes;

        self.counters.peak_unfinished_sites = self
            .counters
            .peak_unfinished_sites
            .max(observation.unfinished_sites);
        self.counters.peak_non_terminal_jobs = self
            .counters
            .peak_non_terminal_jobs
            .max(observation.non_terminal_jobs);
        self.counters.peak_busy_workers = self
            .counters
            .peak_busy_workers
            .max(observation.busy_workers);
        self.counters.peak_active_reservations = self
            .counters
            .peak_active_reservations
            .max(observation.active_reservations);
        self.counters.peak_active_hunt_jobs = self
            .counters
            .peak_active_hunt_jobs
            .max(observation.active_hunt_jobs);
        self.counters.peak_hunt_target_reservations = self
            .counters
            .peak_hunt_target_reservations
            .max(observation.live_hunt_target_reservations);
        self.counters.peak_carcass_nodes = self
            .counters
            .peak_carcass_nodes
            .max(observation.carcass_nodes);
        self.counters.peak_stone_pressure_nodes_reached = self
            .counters
            .peak_stone_pressure_nodes_reached
            .max(observation.stone_pressure_nodes_reached);
        self.counters.reservation_creations_total = self
            .counters
            .reservation_creations_total
            .saturating_add(observation.reservation_creations);
        self.counters.reservation_releases_total = self
            .counters
            .reservation_releases_total
            .saturating_add(observation.reservation_releases);
        if observation.idle_deficit_window_started {
            self.counters.idle_deficit_windows =
                self.counters.idle_deficit_windows.saturating_add(1);
        }
        self.counters.peak_desired_field_jobs = self
            .counters
            .peak_desired_field_jobs
            .max(observation.desired_field_jobs);
        self.counters.peak_seed_demand_recipe_runs = self
            .counters
            .peak_seed_demand_recipe_runs
            .max(observation.seed_demand_recipe_runs);
        self.counters.peak_passive_unattended_workbench_slots = self
            .counters
            .peak_passive_unattended_workbench_slots
            .max(observation.passive_unattended_workbench_slots);
        self.counters
            .peak_ready_to_unload_unattended_workbench_slots = self
            .counters
            .peak_ready_to_unload_unattended_workbench_slots
            .max(observation.ready_to_unload_unattended_workbench_slots);

        self.trace.push(AutonomyTraceEntry {
            second: observation.second,
            current_season: observation.current_season,
            signals: observation.signals,
            total_citizens: observation.total_citizens,
            alive_citizens: observation.alive_citizens,
            citizen_move_targets: observation.citizen_move_targets,
            citizen_routes: observation.citizen_routes,
            ready_food_owned: observation.ready_food_owned,
            total_ready_food_owned: observation.total_ready_food_owned,
            ready_food_access_gap: observation.ready_food_access_gap,
            stranded_output_ready_owned: observation.stranded_output_ready_owned,
            pending_ready_to_unload_owned: observation.pending_ready_to_unload_owned,
            stable_food_owned: observation.stable_food_owned,
            potential_food_owned: observation.potential_food_owned,
            emergency_food_owned: observation.emergency_food_owned,
            max_hunger: observation.max_hunger,
            starvation_deaths: observation.starvation_deaths,
            shortages: observation.shortages,
            unfinished_sites: observation.unfinished_sites,
            non_terminal_jobs: observation.non_terminal_jobs,
            open_jobs: observation.open_jobs,
            claimed_jobs: observation.claimed_jobs,
            blocked_jobs: observation.blocked_jobs,
            blocked_workstation_output_jobs: observation.blocked_workstation_output_jobs,
            suspended_jobs: observation.suspended_jobs,
            active_job_counts: observation.active_job_counts,
            active_reservations: observation.active_reservations,
            reservation_creations: observation.reservation_creations,
            reservation_releases: observation.reservation_releases,
            active_hunt_jobs: observation.active_hunt_jobs,
            busy_workers: observation.busy_workers,
            claimed_non_recipe_jobs: observation.claimed_non_recipe_jobs,
            live_hunt_target_reservations: observation.live_hunt_target_reservations,
            remaining_huntable_wildlife: observation.remaining_huntable_wildlife,
            carcass_nodes: observation.carcass_nodes,
            blocked_job_families: observation.blocked_job_families,
            blocked_job_reasons: observation.blocked_job_reasons,
            renewable_food_stock: observation.renewable_food_stock,
            stone_pressure_stock: observation.stone_pressure_stock,
            idle_deficit_streak: observation.idle_deficit_streak,
            desired_field_jobs: observation.desired_field_jobs,
            seed_demand_recipe_runs: observation.seed_demand_recipe_runs,
            passive_unattended_workbench_slots: observation.passive_unattended_workbench_slots,
            ready_to_unload_unattended_workbench_slots: observation
                .ready_to_unload_unattended_workbench_slots,
            active_unattended_workstation_workers: observation
                .active_unattended_workstation_workers,
            field_states: observation.field_states,
            claimed_field_work: observation.claimed_field_work,
            progression: observation.progression,
        });
    }

    pub fn record_runtime_invariant_failure(&mut self, second: u32, violations: Vec<String>) {
        self.runtime_invariant_failure = Some(RuntimeInvariantFailure {
            second,
            milestone: self.latest_milestone_before_or_at(second),
            violations,
        });
    }
}
