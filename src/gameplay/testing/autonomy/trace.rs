use std::fmt::Write as _;
use std::fs;

use std::sync::atomic::{AtomicU64, Ordering};

use super::report::{AutonomySignal, SettlementAutonomyReport};
use crate::gameplay::farming::FieldLifecycleStage;
use crate::gameplay::jobs::{FieldWorkStep, JobKind};
use crate::gameplay::read_model::diagnostics::{BlockedJobFamilySummary, BlockedJobReasonSummary};
use crate::gameplay::settlement::ResourceId;
use crate::gameplay::world::{GridPosition, Season};
use crate::prelude::*;

static AUTONOMY_TRACE_ARTIFACT_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutonomyResourceShortage {
    pub resource: ResourceId,
    pub amount: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutonomyJobCount {
    pub kind: JobKind,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AutonomyRenewableFoodStock {
    pub label: String,
    pub remaining: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AutonomyPressureNodeStock {
    pub label: String,
    pub remaining: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutonomyProgressionSite {
    pub building: String,
    pub position: GridPosition,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AutonomyRaisedResourceTarget {
    pub resource: String,
    pub previous_amount: u32,
    pub current_amount: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutonomyProgressionTrace {
    pub completed_once: Vec<&'static str>,
    pub active_repeatable: Vec<&'static str>,
    pub newly_completed: Vec<&'static str>,
    pub newly_queued_sites: Vec<AutonomyProgressionSite>,
    pub raised_targets: Vec<AutonomyRaisedResourceTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutonomyFieldState {
    pub label: String,
    pub stage: FieldLifecycleStage,
    pub total_cells: u32,
    pub plowed_cells: u32,
    pub prepared_cells: u32,
    pub sown_cells: u32,
    pub tending_complete_cells: u32,
    pub harvestable_cells: u32,
    pub harvested_cells: u32,
    pub plowed: bool,
    pub sown: bool,
    pub harvest_ready: bool,
    pub tending_complete: bool,
    pub harvested: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutonomyClaimedFieldWork {
    pub field_label: String,
    pub worker_label: String,
    pub step: FieldWorkStep,
    pub target_cell: GridPosition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutonomyTraceEntry {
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
    pub desired_field_jobs: usize,
    pub seed_demand_recipe_runs: u32,
    pub passive_unattended_workbench_slots: usize,
    pub ready_to_unload_unattended_workbench_slots: usize,
    pub active_unattended_workstation_workers: usize,
    pub field_states: Vec<AutonomyFieldState>,
    pub claimed_field_work: Vec<AutonomyClaimedFieldWork>,
    pub progression: Option<AutonomyProgressionTrace>,
}

pub fn write_autonomy_trace_artifact(
    report: &SettlementAutonomyReport,
) -> std::io::Result<PathBuf> {
    let artifact_id = AUTONOMY_TRACE_ARTIFACT_COUNTER.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(trace_artifact_file_name(report, artifact_id));
    fs::write(&path, autonomy_trace_artifact_contents(report))?;
    Ok(path)
}

fn trace_artifact_file_name(report: &SettlementAutonomyReport, artifact_id: u64) -> String {
    let prefix = report
        .diagnostic_label
        .map(sanitize_diagnostic_label)
        .filter(|label| !label.is_empty())
        .map_or_else(
            || String::from("gatherers-autonomy"),
            |label| format!("gatherers-autonomy-{label}"),
        );
    format!("{prefix}-{}-{artifact_id}.log", std::process::id())
}

fn sanitize_diagnostic_label(label: &str) -> String {
    let mut sanitized = String::with_capacity(label.len());
    let mut previous_was_dash = false;
    for ch in label.chars() {
        if ch.is_ascii_alphanumeric() {
            sanitized.push(ch.to_ascii_lowercase());
            previous_was_dash = false;
            continue;
        }
        if !previous_was_dash && !sanitized.is_empty() {
            sanitized.push('-');
            previous_was_dash = true;
        }
    }
    sanitized.trim_matches('-').to_string()
}

pub fn autonomy_trace_artifact_contents(report: &SettlementAutonomyReport) -> String {
    let mut output = String::new();
    output.push_str("Settlement autonomy diagnostic trace\n");
    if let Some(label) = report.diagnostic_label {
        writeln!(output, "diagnostic_label: {label}")
            .expect("writing autonomy trace should not fail");
    }
    writeln!(output, "seconds_simulated: {}", report.seconds_simulated)
        .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "observed_signals: {}",
        format_autonomy_signals(&report.observed_signals)
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "observed_signal_seconds: {}",
        format_autonomy_signal_seconds(&report.observed_signal_seconds)
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "observed_season_seconds: {}",
        format_season_seconds(&report.observed_season_seconds)
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "observed_progression_stage_seconds: {}",
        format_progression_stage_seconds(&report.observed_progression_stage_seconds)
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "max_consecutive_idle_deficit_seconds: {}",
        report.max_consecutive_idle_deficit_seconds
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "final_ready_food_owned: {}",
        report.final_ready_food_owned
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "final_total_ready_food_owned: {}",
        report.final_total_ready_food_owned
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "final_ready_food_access_gap: {}",
        report.final_ready_food_access_gap
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "final_stable_food_owned: {}",
        report.final_stable_food_owned
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "final_potential_food_owned: {}",
        report.final_potential_food_owned
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "final_emergency_food_owned: {}",
        report.final_emergency_food_owned
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "final_unfinished_sites: {}",
        report.final_unfinished_sites
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "final_non_terminal_jobs: {}",
        report.final_non_terminal_jobs
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "final_blocked_families: {}",
        report.trace.last().map_or_else(
            || String::from("none"),
            |entry| { format_blocked_job_families(&entry.blocked_job_families) }
        )
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "final_blocked_reasons: {}",
        report.trace.last().map_or_else(
            || String::from("none"),
            |entry| { format_blocked_job_reasons(&entry.blocked_job_reasons) }
        )
    )
    .expect("writing autonomy trace should not fail");
    writeln!(output, "final_busy_workers: {}", report.final_busy_workers)
        .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "final_active_hunt_jobs: {}",
        report.final_active_hunt_jobs
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "final_hunt_target_reservations: {}",
        report.final_hunt_target_reservations
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "final_remaining_huntable_wildlife: {}",
        report.final_remaining_huntable_wildlife
    )
    .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "final_carcass_nodes: {}",
        report.final_carcass_nodes
    )
    .expect("writing autonomy trace should not fail");
    writeln!(output, "counters: {:?}", report.counters)
        .expect("writing autonomy trace should not fail");
    writeln!(
        output,
        "runtime_invariant_failure: {:?}",
        report.runtime_invariant_failure
    )
    .expect("writing autonomy trace should not fail");
    writeln!(output, "death_reasons: {:?}", report.death_reasons)
        .expect("writing autonomy trace should not fail");
    output.push_str("trace:\n");
    for entry in &report.trace {
        writeln!(output, "{}", format_autonomy_trace_entry(entry))
            .expect("writing autonomy trace should not fail");
    }
    output
}

fn format_autonomy_trace_entry(entry: &AutonomyTraceEntry) -> String {
    format!(
        "t={:04} season={} citizens=[alive:{}/{} busy:{} move_targets:{} routes:{}] food=[fetchable_ready:{} total_ready:{} ready_gap:{} stranded_output:{} pending_ready:{} stable_ready:{} convertible_potential:{} emergency:{} max_hunger:{} starvation_deaths:{}] shortages=[{}] jobs=[open:{} claimed:{} claimed_non_recipe:{} blocked:{} blocked_output:{} suspended:{} total:{} by_kind:{} blocked_families:{} blocked_reasons:{}] unattended=[passive:{} ready:{} active_workers:{}] reservations=[active:{} +{} -{} hunt_targets:{}] hunt=[jobs:{} wildlife:{} carcasses:{}] unfinished_sites={} idle_streak={} farming=[desired_jobs:{} seed_recipe_runs:{} fields:{} claimed_field_work:{}] signals=[{}] renewable=[{}] stone_pressure=[{}] progression=[{}]",
        entry.second,
        entry.current_season.display_name(),
        entry.alive_citizens,
        entry.total_citizens,
        entry.busy_workers,
        entry.citizen_move_targets,
        entry.citizen_routes,
        entry.ready_food_owned,
        entry.total_ready_food_owned,
        entry.ready_food_access_gap,
        entry.stranded_output_ready_owned,
        entry.pending_ready_to_unload_owned,
        entry.stable_food_owned,
        entry.potential_food_owned,
        entry.emergency_food_owned,
        entry.max_hunger,
        entry.starvation_deaths,
        format_autonomy_shortages(&entry.shortages),
        entry.open_jobs,
        entry.claimed_jobs,
        entry.claimed_non_recipe_jobs,
        entry.blocked_jobs,
        entry.blocked_workstation_output_jobs,
        entry.suspended_jobs,
        entry.non_terminal_jobs,
        format_autonomy_job_counts(&entry.active_job_counts),
        format_blocked_job_families(&entry.blocked_job_families),
        format_blocked_job_reasons(&entry.blocked_job_reasons),
        entry.passive_unattended_workbench_slots,
        entry.ready_to_unload_unattended_workbench_slots,
        entry.active_unattended_workstation_workers,
        entry.active_reservations,
        entry.reservation_creations,
        entry.reservation_releases,
        entry.live_hunt_target_reservations,
        entry.active_hunt_jobs,
        entry.remaining_huntable_wildlife,
        entry.carcass_nodes,
        entry.unfinished_sites,
        entry.idle_deficit_streak,
        entry.desired_field_jobs,
        entry.seed_demand_recipe_runs,
        format_field_states(&entry.field_states),
        format_claimed_field_work(&entry.claimed_field_work),
        format_autonomy_signals(&entry.signals),
        format_renewable_food_stock(&entry.renewable_food_stock),
        format_pressure_node_stock(&entry.stone_pressure_stock),
        format_progression_trace(&entry.progression),
    )
}

fn format_field_states(fields: &[AutonomyFieldState]) -> String {
    if fields.is_empty() {
        return String::from("none");
    }

    fields
        .iter()
        .map(|field| {
            format!(
                "{}:{} total={} prepared={} sown={} harvestable={} harvested={}",
                field.label,
                field.stage.as_ref(),
                field.total_cells,
                field.prepared_cells,
                field.sown_cells,
                field.harvestable_cells,
                field.harvested_cells,
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn format_claimed_field_work(claims: &[AutonomyClaimedFieldWork]) -> String {
    if claims.is_empty() {
        return String::from("none");
    }

    claims
        .iter()
        .map(|claim| {
            format!(
                "{}:{}@({}, {}) by {}",
                claim.field_label,
                claim.step.diagnostic_label(),
                claim.target_cell.0.x,
                claim.target_cell.0.y,
                claim.worker_label,
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn format_autonomy_signals(signals: &BTreeSet<AutonomySignal>) -> String {
    if signals.is_empty() {
        return String::from("none");
    }

    signals
        .iter()
        .map(|signal| signal.label())
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_autonomy_signal_seconds(signal_seconds: &BTreeMap<AutonomySignal, u32>) -> String {
    if signal_seconds.is_empty() {
        return String::from("none");
    }

    signal_seconds
        .iter()
        .map(|(signal, second)| format!("{}@{second}", signal.label()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_autonomy_shortages(shortages: &[AutonomyResourceShortage]) -> String {
    if shortages.is_empty() {
        return String::from("none");
    }

    shortages
        .iter()
        .map(|shortage| format!("{}:{}", shortage.resource.raw(), shortage.amount))
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_autonomy_job_counts(job_counts: &[AutonomyJobCount]) -> String {
    if job_counts.is_empty() {
        return String::from("none");
    }

    job_counts
        .iter()
        .map(|job_count| format!("{}:{}", job_count.kind.diagnostic_label(), job_count.count))
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_blocked_job_families(families: &[BlockedJobFamilySummary]) -> String {
    if families.is_empty() {
        return String::from("none");
    }

    families
        .iter()
        .map(|family| format!("{}:{}", family.label, family.count))
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_blocked_job_reasons(reasons: &[BlockedJobReasonSummary]) -> String {
    if reasons.is_empty() {
        return String::from("none");
    }

    reasons
        .iter()
        .map(|reason| format!("{}:{}", reason.label, reason.count))
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_renewable_food_stock(stock: &[AutonomyRenewableFoodStock]) -> String {
    if stock.is_empty() {
        return String::from("none");
    }

    stock
        .iter()
        .map(|resource| format!("{}:{}", resource.label, resource.remaining))
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_pressure_node_stock(stock: &[AutonomyPressureNodeStock]) -> String {
    if stock.is_empty() {
        return String::from("none");
    }

    stock
        .iter()
        .map(|resource| format!("{}:{}", resource.label, resource.remaining))
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_progression_stage_seconds(stage_seconds: &BTreeMap<&'static str, Vec<u32>>) -> String {
    if stage_seconds.is_empty() {
        return String::from("none");
    }

    stage_seconds
        .iter()
        .map(|(stage_id, seconds)| format!("{stage_id}@{}", format_seconds(seconds)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_season_seconds(stage_seconds: &BTreeMap<&'static str, Vec<u32>>) -> String {
    if stage_seconds.is_empty() {
        return String::from("none");
    }

    stage_seconds
        .iter()
        .map(|(season, seconds)| format!("{season}@{}", format_seconds(seconds)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_progression_trace(progression: &Option<AutonomyProgressionTrace>) -> String {
    let Some(progression) = progression else {
        return String::from("none");
    };

    format!(
        "completed:{} active:{} fired:{} queued:{} raised:{}",
        format_stage_ids(&progression.completed_once),
        format_stage_ids(&progression.active_repeatable),
        format_stage_ids(&progression.newly_completed),
        format_progression_sites(&progression.newly_queued_sites),
        format_raised_targets(&progression.raised_targets),
    )
}

fn format_stage_ids(stage_ids: &[&'static str]) -> String {
    if stage_ids.is_empty() {
        return String::from("none");
    }

    stage_ids.join(", ")
}

fn format_progression_sites(sites: &[AutonomyProgressionSite]) -> String {
    if sites.is_empty() {
        return String::from("none");
    }

    sites
        .iter()
        .map(|site| {
            format!(
                "{}@{},{}",
                site.building, site.position.0.x, site.position.0.y
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_raised_targets(targets: &[AutonomyRaisedResourceTarget]) -> String {
    if targets.is_empty() {
        return String::from("none");
    }

    targets
        .iter()
        .map(|target| {
            format!(
                "{}:{}->{}",
                target.resource, target.previous_amount, target.current_amount
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_seconds(seconds: &[u32]) -> String {
    if seconds.is_empty() {
        return String::from("none");
    }

    seconds
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::jobs::{JobBlocker, JobKind};
    use crate::gameplay::read_model::diagnostics::{
        BlockedJobFamilySummary, BlockedJobReasonSummary,
    };

    fn trace_entry(second: u32, idle_deficit_streak: u32) -> AutonomyTraceEntry {
        let mut signals = BTreeSet::new();
        if second >= 2 {
            signals.insert(AutonomySignal::RenewableFoodHarvested);
        }

        AutonomyTraceEntry {
            second,
            current_season: if second < 3 {
                Season::Spring
            } else {
                Season::Summer
            },
            signals,
            total_citizens: 2,
            alive_citizens: 1,
            citizen_move_targets: usize::from(second >= 2),
            citizen_routes: usize::from(second >= 2),
            ready_food_owned: second.saturating_add(1),
            total_ready_food_owned: second.saturating_add(1)
                + second.saturating_sub(1)
                + u32::from(second >= 3),
            ready_food_access_gap: second.saturating_sub(1) + u32::from(second >= 3),
            stranded_output_ready_owned: second.saturating_sub(1),
            pending_ready_to_unload_owned: u32::from(second >= 3),
            stable_food_owned: second,
            potential_food_owned: second.saturating_add(2),
            emergency_food_owned: second.saturating_sub(1),
            max_hunger: 80 + second,
            starvation_deaths: usize::from(second >= 4),
            shortages: vec![AutonomyResourceShortage {
                resource: test_id("berries"),
                amount: 5_u32.saturating_sub(second),
            }],
            unfinished_sites: 2,
            non_terminal_jobs: 3,
            open_jobs: 1,
            claimed_jobs: 2,
            blocked_jobs: 0,
            blocked_workstation_output_jobs: usize::from(second >= 3),
            suspended_jobs: 0,
            active_job_counts: vec![AutonomyJobCount {
                kind: JobKind::Harvest,
                count: 2,
            }],
            active_reservations: usize::from(second >= 2),
            reservation_creations: usize::from(second == 2),
            reservation_releases: usize::from(second == 4),
            active_hunt_jobs: usize::from(second >= 2),
            busy_workers: 1,
            claimed_non_recipe_jobs: 1,
            live_hunt_target_reservations: usize::from(second >= 2),
            remaining_huntable_wildlife: usize::from(second < 4),
            carcass_nodes: usize::from(second >= 4),
            blocked_job_families: vec![BlockedJobFamilySummary {
                kind: JobKind::Harvest,
                label: String::from("Harvest"),
                count: usize::from(second >= 2),
            }],
            blocked_job_reasons: vec![BlockedJobReasonSummary {
                blocker: JobBlocker::MissingTool {
                    tool: test_id("stone_axe"),
                },
                label: String::from("Missing Stone Axe"),
                count: usize::from(second >= 2),
            }],
            renewable_food_stock: vec![AutonomyRenewableFoodStock {
                label: String::from("River Fishing Spot"),
                remaining: 8_u32.saturating_sub(second),
            }],
            stone_pressure_stock: vec![AutonomyPressureNodeStock {
                label: String::from("Far Stone Outcrop"),
                remaining: 10_u32.saturating_sub(second),
            }],
            idle_deficit_streak,
            desired_field_jobs: usize::from(second >= 2) * 3,
            seed_demand_recipe_runs: u32::from(second >= 3) * 2,
            passive_unattended_workbench_slots: usize::from(second >= 2),
            ready_to_unload_unattended_workbench_slots: usize::from(second >= 4),
            active_unattended_workstation_workers: usize::from(second == 2),
            field_states: vec![],
            claimed_field_work: vec![],
            progression: None,
        }
    }

    fn artifact_path_from_message(message: &str) -> &Path {
        let artifact_line = message
            .lines()
            .find(|line| line.starts_with("trace artifact: "))
            .expect("failure message should include an artifact path");
        let path = artifact_line
            .strip_prefix("trace artifact: ")
            .expect("artifact prefix should be present");
        Path::new(path)
    }

    #[test]
    fn autonomy_failure_messages_write_trace_artifacts_with_stall_context() {
        let report = SettlementAutonomyReport {
            seconds_simulated: 4,
            max_consecutive_idle_deficit_seconds: 2,
            trace: vec![
                trace_entry(1, 0),
                trace_entry(2, 1),
                trace_entry(3, 2),
                trace_entry(4, 0),
            ],
            ..SettlementAutonomyReport::default()
        };

        let message = report.failure_message("sandbox lost all active jobs");
        let artifact_path = artifact_path_from_message(&message);
        let artifact = fs::read_to_string(artifact_path).unwrap();

        assert!(message.contains("sandbox lost all active jobs"));
        assert!(message.contains("observed_signal_seconds"));
        assert!(message.contains("trace: ["));
        assert!(message.contains("second: 2"));
        assert!(message.contains("second: 3"));
        assert!(artifact.contains("Settlement autonomy diagnostic trace"));
        assert!(artifact.contains("observed_signal_seconds:"));
        assert!(artifact.contains("citizens=[alive:1/2 busy:1"));
        assert!(artifact.contains("jobs=[open:1 claimed:2"));
        assert!(artifact.contains("final_blocked_reasons: Missing Stone Axe:1"));
        assert!(artifact.contains("blocked_reasons:Missing Stone Axe:1"));
        assert!(artifact.contains("reservations=[active:1 +1 -0"));
        assert!(artifact.contains("move_targets:1 routes:1"));
        assert!(artifact.contains("stone_pressure=[Far Stone Outcrop:8]"));
        assert!(artifact.contains("t=0002"));
        assert!(artifact.contains("t=0003"));
    }

    #[test]
    fn autonomy_trace_artifacts_use_scenario_specific_file_names_when_available() {
        let report = SettlementAutonomyReport {
            diagnostic_label: Some("sandbox medium regression"),
            observed_progression_stage_seconds: BTreeMap::from([("second_wave", vec![3])]),
            ..SettlementAutonomyReport::default()
        };

        let path = write_autonomy_trace_artifact(&report).unwrap();
        let artifact = fs::read_to_string(&path).unwrap();

        assert!(
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .contains("sandbox-medium-regression")
        );
        assert!(artifact.contains("diagnostic_label: sandbox medium regression"));
        assert!(artifact.contains("observed_progression_stage_seconds: second_wave@3"));

        fs::remove_file(path).unwrap();
    }
}
