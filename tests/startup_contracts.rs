use std::process::{Command, Output};
use std::{fs, path::PathBuf};

use serde::Deserialize;

use gatherers2::gameplay::world::bootstrap::{
    PROCEDURAL_SEED_STREAM_CONTRACT_ID, PROCEDURAL_WORLD_IDENTITY_POLICY_ID,
    ProceduralGenerationProvenance, ProceduralGenerationRequestContract,
    ProceduralReviewFarmingSummary, ProceduralReviewResourceAmount, ProceduralWorldIdentitySummary,
    ProceduralWorldOverviewSummary, ProceduralWorldRequest, presets::ProceduralStartPresetRegistry,
};

const START_VARIANT_ENV: &str = "GATHERERS_START_VARIANT";
const STARTUP_SCREENSHOT_ENV: &str = "GATHERERS_STARTUP_SCREENSHOT";
const STARTUP_SCREENSHOT_DELAY_ENV: &str = "GATHERERS_STARTUP_SCREENSHOT_DELAY_FRAMES";
const ENABLE_REMOTE_ENV: &str = "GATHERERS_ENABLE_REMOTE";
const STARTUP_PROBE_STEPS_ENV: &str = "GATHERERS_STARTUP_PROBE_CAPTURE_STEPS";
const SEED_ENV: &str = "GATHERERS_SEED";
const START_POLICY_ENV: &str = "GATHERERS_START_POLICY";

#[derive(Debug, Deserialize)]
struct StartupContractProbeSummary {
    selected_start_variant: String,
    start_variant_id: String,
    authored_scenario_id: Option<String>,
    seed: Option<u64>,
    world_request: Option<ProceduralWorldRequest>,
    resolved_landscape_profile_id: Option<String>,
    generation_request: Option<ProceduralGenerationRequestContract>,
    generation_summary: Option<String>,
    world_identity: Option<ProceduralWorldIdentitySummary>,
    world_overview: Option<ProceduralWorldOverviewSummary>,
    generation_provenance: Option<ProceduralGenerationProvenance>,
    rerun_command: Option<String>,
    farming: ProceduralReviewFarmingSummary,
    settlement_count: usize,
    player_settlement_count: usize,
    ai_settlement_count: usize,
    remote_plugin: bool,
    remote_http_plugin: bool,
    screenshot_entities: usize,
}

#[derive(Debug, Deserialize)]
struct StartVariantListing {
    id: String,
    label: String,
    description: String,
    kind: String,
    default_seed: Option<u64>,
    default_start_policy: Option<StartPolicyListing>,
    #[serde(default)]
    available_start_policies: Vec<StartPolicyListing>,
    rerun_command: String,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
struct StartPolicyListing {
    id: String,
    label: String,
    description: String,
}

fn clear_startup_env(command: &mut Command) -> &mut Command {
    command
        .env_remove(START_VARIANT_ENV)
        .env_remove(STARTUP_SCREENSHOT_ENV)
        .env_remove(STARTUP_SCREENSHOT_DELAY_ENV)
        .env_remove(ENABLE_REMOTE_ENV)
        .env_remove(STARTUP_PROBE_STEPS_ENV)
        .env_remove(SEED_ENV)
        .env_remove(START_POLICY_ENV)
}

fn startup_probe_command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_startup_contract_probe"));
    clear_startup_env(&mut command);
    command
}

fn gatherers_main_command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_gatherers2"));
    clear_startup_env(&mut command);
    command
}

fn decode_probe_summary(output: Output) -> StartupContractProbeSummary {
    assert!(
        output.status.success(),
        "startup probe failed\nstatus: {:?}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout)
        .expect("startup probe should print exactly one JSON summary")
}

fn decode_start_variant_listing(output: Output) -> Vec<StartVariantListing> {
    assert!(
        output.status.success(),
        "startup start-variant listing failed\nstatus: {:?}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout)
        .expect("startup probe list mode should print exactly one JSON array")
}

fn resource_amount(entries: &[ProceduralReviewResourceAmount], resource: &str) -> u32 {
    entries
        .iter()
        .find(|entry| entry.resource == resource)
        .map(|entry| entry.amount)
        .unwrap_or_default()
}

#[test]
fn default_startup_selects_guided_opening_without_optional_bootstrap_features() {
    let summary = decode_probe_summary(
        startup_probe_command()
            .output()
            .expect("startup probe should run"),
    );

    assert_eq!(summary.selected_start_variant, "guided_opening");
    assert_eq!(summary.start_variant_id, "guided_opening");
    assert_eq!(
        summary.authored_scenario_id.as_deref(),
        Some("guided_opening")
    );
    assert_eq!(summary.seed, None);
    assert_eq!(summary.world_request, None);
    assert_eq!(summary.generation_request, None);
    assert_eq!(
        summary.rerun_command.as_deref(),
        Some("just run-start-variant guided_opening")
    );
    assert_eq!(summary.player_settlement_count, 1);
    assert_eq!(
        summary.settlement_count,
        summary.player_settlement_count + summary.ai_settlement_count
    );
    assert_eq!(summary.farming.cultivation_unlock_label, "Cultivation");
    assert!(!summary.farming.cultivation_unlock_available);
    let barley = summary
        .farming
        .crop_availability
        .iter()
        .find(|crop| crop.crop == "barley")
        .expect("guided startup probe should expose barley crop availability");
    assert!(!barley.unlocked);
    assert_eq!(barley.seed_resource, "barley_grain");
    assert!(
        barley
            .required_tools
            .iter()
            .any(|tool| tool == "primitive_spud")
    );
    assert_eq!(
        resource_amount(&summary.farming.seed_stock, "barley_grain"),
        0
    );
    assert_eq!(
        resource_amount(&summary.farming.cultivation_tool_stock, "primitive_spud"),
        0
    );
    assert!(summary.farming.seeded_fields.is_empty());
    assert!(summary.farming.nearby_plantable_land.iter().any(|entry| {
        entry.crop == "barley"
            && entry.valid_designations > 0
            && entry.plantable_cells >= 4
            && entry.largest_designation_area >= 4
    }));
    assert!(!summary.remote_plugin);
    assert!(!summary.remote_http_plugin);
    assert_eq!(summary.screenshot_entities, 0);
}

#[test]
fn sandbox_startup_probe_reports_unlocked_but_unseeded_farming_state() {
    let summary = decode_probe_summary(
        startup_probe_command()
            .arg("--start-variant")
            .arg("sandbox")
            .output()
            .expect("startup probe should run"),
    );

    assert_eq!(summary.start_variant_id, "sandbox");
    assert_eq!(summary.authored_scenario_id.as_deref(), Some("sandbox"));
    assert!(summary.farming.cultivation_unlock_available);
    let barley = summary
        .farming
        .crop_availability
        .iter()
        .find(|crop| crop.crop == "barley")
        .expect("sandbox startup probe should expose barley crop availability");
    assert!(barley.unlocked);
    assert_eq!(
        resource_amount(&summary.farming.seed_stock, "barley_grain"),
        0
    );
    assert_eq!(
        resource_amount(&summary.farming.cultivation_tool_stock, "primitive_spud"),
        0
    );
    assert!(summary.farming.seeded_fields.is_empty());
    assert!(summary.farming.nearby_plantable_land.iter().any(|entry| {
        entry.crop == "barley"
            && entry.valid_designations > 0
            && entry.plantable_cells >= 4
            && entry.largest_designation_area >= 4
    }));
}

#[test]
fn invalid_start_variant_ids_fail_with_a_clear_bootstrap_error() {
    let output = startup_probe_command()
        .env(START_VARIANT_ENV, "missing_scenario")
        .output()
        .expect("startup probe should run");

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("failed to bootstrap startup contract probe"));
    assert!(stderr.contains("unknown start variant `missing_scenario`"));
    assert!(stderr.contains("startup request: start_variant=missing_scenario"));
    assert!(stderr.contains("guided_opening"));
    assert!(stderr.contains("sandbox"));
}

#[test]
fn startup_probe_enables_remote_plugins_from_env() {
    let summary = decode_probe_summary(
        startup_probe_command()
            .env(ENABLE_REMOTE_ENV, "1")
            .output()
            .expect("startup probe should run"),
    );

    assert!(summary.remote_plugin);
    assert!(summary.remote_http_plugin);
}

#[test]
fn startup_probe_respects_screenshot_delay_before_spawning_capture_requests() {
    let before_delay = decode_probe_summary(
        startup_probe_command()
            .env(STARTUP_SCREENSHOT_ENV, "/tmp/startup-contract-before.png")
            .env(STARTUP_SCREENSHOT_DELAY_ENV, "2")
            .env(STARTUP_PROBE_STEPS_ENV, "2")
            .output()
            .expect("startup probe should run"),
    );
    assert_eq!(before_delay.screenshot_entities, 0);

    let after_delay = decode_probe_summary(
        startup_probe_command()
            .env(STARTUP_SCREENSHOT_ENV, "/tmp/startup-contract-after.png")
            .env(STARTUP_SCREENSHOT_DELAY_ENV, "2")
            .env(STARTUP_PROBE_STEPS_ENV, "3")
            .output()
            .expect("startup probe should run"),
    );
    assert_eq!(after_delay.screenshot_entities, 1);
}

#[test]
fn main_exits_non_zero_and_emits_clear_stderr_when_bootstrap_fails() {
    let output = gatherers_main_command()
        .env(START_VARIANT_ENV, "missing_scenario")
        .output()
        .expect("gatherers2 binary should run");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("failed to bootstrap Gatherers 2"));
    assert!(stderr.contains("unknown start variant `missing_scenario`"));
    assert!(stderr.contains("startup request: start_variant=missing_scenario"));
    assert!(stderr.contains("guided_opening"));
    assert!(stderr.contains("sandbox"));
}

#[test]
fn procedural_start_variants_expose_selected_seed_in_probe_summary() {
    let summary = decode_probe_summary(
        startup_probe_command()
            .env(START_VARIANT_ENV, "bounded_v1")
            .env(SEED_ENV, "0")
            .output()
            .expect("startup probe should run"),
    );

    assert_eq!(
        summary.selected_start_variant,
        "generated:Bounded start (v1) / Seeded camp opening (v1) / seed 0"
    );
    assert_eq!(summary.start_variant_id, "bounded_v1");
    assert_eq!(summary.authored_scenario_id, None);
    assert_eq!(summary.seed, Some(0));
    let world_request = summary
        .world_request
        .as_ref()
        .expect("procedural startup probe should expose a gameplay-owned world request");
    assert_eq!(
        world_request.start_policy.policy_id.as_ref(),
        "seeded_camp_v1"
    );
    assert_eq!(
        world_request.start_policy.label.as_ref(),
        "Seeded camp opening (v1)"
    );
    assert_eq!(world_request.requested_seed, 0);
    assert_eq!(
        summary.resolved_landscape_profile_id.as_deref(),
        Some("rich_bounded_v1")
    );
    let world_identity = summary
        .world_identity
        .as_ref()
        .expect("procedural startup probe should expose world identity");
    assert_eq!(
        world_identity.start_policy_label,
        "Seeded camp opening (v1)"
    );
    assert_eq!(world_identity.world_label, "Rich bounded landscape (v1)");
    assert!(
        world_identity
            .world_identity_source_label
            .contains("World grammar")
    );
    assert!(
        world_identity
            .geography_summary
            .contains("Balanced bounded river")
    );
    assert_eq!(world_identity.watercourse_read, "bounded river reach");
    assert!(
        world_identity
            .pacing_read
            .contains("Balanced seeded-camp opening")
    );
    assert_eq!(
        summary.rerun_command.as_deref(),
        Some("just run-start-variant bounded_v1 0")
    );
    let generation_request = summary
        .generation_request
        .expect("procedural starts should expose a generation request contract");
    assert_eq!(generation_request.start_policy_id(), "seeded_camp_v1");
    assert_eq!(generation_request.requested_seed(), 0);
    assert_eq!(generation_request.retry_policy_max_attempts, 3);
    assert_eq!(
        generation_request.seed_stream_contract_id.as_ref(),
        PROCEDURAL_SEED_STREAM_CONTRACT_ID
    );
    assert_eq!(
        generation_request.world_identity_policy_id(),
        PROCEDURAL_WORLD_IDENTITY_POLICY_ID
    );
    assert_eq!(
        generation_request
            .stages()
            .iter()
            .map(|stage| stage.stage.to_string())
            .collect::<Vec<_>>(),
        vec![
            "topology",
            "siting",
            "resources",
            "wildlife",
            "validation",
            "diagnostics",
        ]
    );
    assert_eq!(
        generation_request
            .landscape_profile_ids()
            .collect::<Vec<_>>(),
        vec![
            "rich_bounded_v1",
            "shoreline_shelf_bounded_v1",
            "highland_pass_bounded_v1",
        ]
    );
    assert!(summary.generation_summary.as_ref().is_some_and(|summary| {
        summary.contains("opening_frame[policy=topology-anchor-opening-frame-v1")
            && summary.contains("ecology_pacing[bundle=")
    }));
    assert!(
        summary
            .generation_provenance
            .as_ref()
            .and_then(|provenance| provenance.resolved_details.opening_frame.as_ref())
            .is_some_and(|opening_frame| !opening_frame.focus_anchors.is_empty())
    );
    assert_eq!(summary.player_settlement_count, 1);
    assert_eq!(
        summary.settlement_count,
        summary.player_settlement_count + summary.ai_settlement_count
    );
    assert!(
        summary.ai_settlement_count > 0,
        "expansion-world procedural starts should bootstrap at least one AI settlement"
    );
    let world_overview = summary
        .world_overview
        .expect("procedural startup probe should expose a world overview summary");
    assert!(world_overview.regions_read.contains("regions:"));
    assert!(world_overview.corridors_read.contains("corridors:"));
    assert!(world_overview.settlements_read.contains("player,"));
    assert!(world_overview.landmarks_read.contains("landmarks:"));
}

#[test]
fn startup_probe_makes_attempt_status_explicit_without_hiding_world_identity() {
    let summary = decode_probe_summary(
        startup_probe_command()
            .arg("--start-variant")
            .arg("ridge_push_v1")
            .arg("--seed")
            .arg("19")
            .output()
            .expect("startup probe should run"),
    );

    assert_eq!(summary.start_variant_id, "ridge_push_v1");
    assert_eq!(summary.seed, Some(19));
    assert_eq!(
        summary.resolved_landscape_profile_id.as_deref(),
        Some("rich_bounded_v1")
    );
    let world_identity = summary
        .world_identity
        .as_ref()
        .expect("startup probe should expose world identity");
    assert_eq!(world_identity.world_label, "Rich bounded landscape (v1)");
    let provenance = summary
        .generation_provenance
        .expect("fallback seed should expose generation provenance");
    assert_eq!(
        provenance.resolved_landscape_profile_id(),
        "rich_bounded_v1"
    );
    if provenance.attempt_index == 0 {
        assert_eq!(
            world_identity.fallback_summary,
            "requested seed resolved on the first attempt"
        );
        assert_eq!(provenance.attempt_seed, 19);
    } else {
        assert!(
            world_identity
                .fallback_summary
                .contains("requested seed needed")
        );
        assert!(
            provenance.attempt_seed
                > summary
                    .seed
                    .expect("procedural retry should keep the requested seed")
        );
    }
    assert!(summary.generation_summary.as_ref().is_some_and(|summary| {
        summary.contains("requested_seed=19")
            && summary.contains(&format!("attempt_index={}", provenance.attempt_index))
            && summary.contains(&format!("attempt_seed={}", provenance.attempt_seed))
            && summary.contains("resolved_landscape_profile=rich_bounded_v1")
    }));
}

#[test]
fn invalid_seed_fails_with_a_clear_bootstrap_error() {
    let output = startup_probe_command()
        .env(START_VARIANT_ENV, "bounded_v1")
        .env(SEED_ENV, "not-a-number")
        .output()
        .expect("startup probe should run");

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("failed to bootstrap startup contract probe"));
    assert!(stderr.contains("invalid seed `not-a-number` from GATHERERS_SEED"));
    assert!(stderr.contains("start_variant=bounded_v1"));
    assert!(stderr.contains("seed=not-a-number"));
}

#[test]
fn startup_probe_cli_flags_select_start_variants_without_manual_env_juggling() {
    let summary = decode_probe_summary(
        startup_probe_command()
            .arg("--start-variant")
            .arg("forager_shore_v1")
            .arg("--seed")
            .arg("7")
            .output()
            .expect("startup probe should run"),
    );

    assert_eq!(summary.start_variant_id, "forager_shore_v1");
    assert_eq!(summary.seed, Some(7));
    assert_eq!(
        summary.rerun_command.as_deref(),
        Some("just run-start-variant forager_shore_v1 7")
    );
}

#[test]
fn startup_probe_supports_explicit_start_policy_selection() {
    let summary = decode_probe_summary(
        startup_probe_command()
            .arg("--start-variant")
            .arg("bounded_v1")
            .arg("--seed")
            .arg("7")
            .arg("--start-policy")
            .arg("blank_start_v1")
            .output()
            .expect("startup probe should run"),
    );

    assert_eq!(summary.start_variant_id, "bounded_v1");
    assert_eq!(summary.seed, Some(7));
    assert_eq!(
        summary.rerun_command.as_deref(),
        Some("just run-start-variant bounded_v1 7 blank_start_v1")
    );
    let world_request = summary
        .world_request
        .expect("procedural startup probe should expose a world request");
    assert_eq!(
        world_request.start_policy.policy_id.as_ref(),
        "blank_start_v1"
    );
    assert_eq!(
        world_request.start_policy.label.as_ref(),
        "Blank start opening (v1)"
    );
}

#[test]
fn startup_probe_lists_start_variants_with_default_seed_and_rerun_commands() {
    let listing = decode_start_variant_listing(
        startup_probe_command()
            .arg("--list-start-variants")
            .output()
            .expect("startup probe should run"),
    );

    let bounded = listing
        .iter()
        .find(|entry| entry.id == "bounded_v1")
        .expect("bounded_v1 should be listed");
    let bounded_default_seed = ProceduralStartPresetRegistry::shared()
        .preset("bounded_v1")
        .expect("bounded_v1 preset should exist")
        .default_seed();
    assert_eq!(bounded.kind, "procedural_preset");
    assert_eq!(bounded.label, "Bounded start (v1)");
    assert!(bounded.description.contains("deterministic"));
    assert_eq!(bounded.default_seed, Some(bounded_default_seed));
    let default_start_policy = bounded
        .default_start_policy
        .as_ref()
        .expect("procedural presets should expose a default start policy");
    assert_eq!(default_start_policy.id, "seeded_camp_v1");
    assert_eq!(default_start_policy.label, "Seeded camp opening (v1)");
    assert!(
        bounded
            .available_start_policies
            .iter()
            .any(|policy| policy.id == "blank_start_v1")
    );
    assert!(
        bounded
            .available_start_policies
            .iter()
            .any(|policy| policy.id == "sparse_camp_v1")
    );
    assert_eq!(
        bounded.rerun_command,
        format!("just run-start-variant bounded_v1 {bounded_default_seed}")
    );

    let guided = listing
        .iter()
        .find(|entry| entry.id == "guided_opening")
        .expect("guided opening should be listed");
    assert_eq!(guided.kind, "authored_scenario");
    assert!(
        guided
            .description
            .contains("no stocked grain, porridge, or spud")
    );
    assert!(
        guided
            .description
            .contains("grain preparation and cultivation")
    );
    assert_eq!(guided.default_seed, None);
    assert_eq!(guided.default_start_policy, None);
    assert!(guided.available_start_policies.is_empty());
    assert_eq!(
        guided.rerun_command,
        "just run-start-variant guided_opening"
    );

    let sandbox = listing
        .iter()
        .find(|entry| entry.id == "sandbox")
        .expect("sandbox should be listed");
    assert_eq!(sandbox.kind, "authored_scenario");
    assert!(sandbox.description.contains("cultivation unlocked"));
    assert!(
        sandbox
            .description
            .contains("no stocked sheaf, grain, porridge, or spud")
    );

    assert!(default_start_policy.description.contains("no grain stages"));
    assert!(default_start_policy.description.contains("no spud"));
    assert!(
        default_start_policy
            .description
            .contains("no cultivation unlock")
    );
}

#[test]
fn helper_recipes_use_start_variant_and_seed_envs_instead_of_retired_scenario_env() {
    let justfile_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("justfile");
    let justfile =
        fs::read_to_string(&justfile_path).expect("justfile should stay readable for coverage");

    assert!(
        !justfile.contains("GATHERERS_HANDCRAFTED_SCENARIO"),
        "helper recipes should not keep the retired handcrafted-only env name alive"
    );
    assert!(
        justfile.contains("GATHERERS_START_VARIANT"),
        "helper recipes should route startup selection through GATHERERS_START_VARIANT"
    );
    assert!(
        justfile.contains("GATHERERS_SEED"),
        "helper recipes should expose GATHERERS_SEED for procedural helper flows"
    );
    assert!(
        justfile.contains("GATHERERS_START_POLICY"),
        "helper recipes should expose GATHERERS_START_POLICY for explicit start-policy flows"
    );
    assert!(
        justfile.contains("procgen-review-snapshot"),
        "helper recipes should expose repo-owned structural snapshot review commands"
    );
    assert!(
        justfile.contains("procgen-review-matrix"),
        "helper recipes should expose repo-owned novelty matrix review commands"
    );
    assert!(
        justfile.contains("start-variants"),
        "helper recipes should expose start-variant enumeration without manual env inspection"
    );
    assert!(
        justfile.contains("run-start-variant"),
        "helper recipes should expose a generic start-variant launcher"
    );
    assert!(
        justfile.contains("startup-probe"),
        "helper recipes should expose a generic startup probe wrapper"
    );
    assert!(
        justfile.contains("procgen-review-capture"),
        "helper recipes should expose repo-owned screenshot review bundles"
    );
    assert!(
        justfile.contains("procedural_review"),
        "helper recipes should route structural review through the repo-owned procedural_review binary"
    );
    assert!(
        justfile.contains("--list-start-variants"),
        "helper recipes should route variant enumeration through the repo-owned startup probe"
    );
    assert!(
        justfile.contains("--start-variant"),
        "helper recipes should route startup probe selection through explicit probe flags"
    );
    assert!(
        justfile.contains("--start-policy"),
        "helper recipes should route explicit start-policy selection through probe and review helpers"
    );
}
