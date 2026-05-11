use std::ffi::OsString;

use bevy::remote::RemoteMethods;
use bevy::remote::RemotePlugin;
use bevy::remote::http::RemoteHttpPlugin;
use bevy::render::view::screenshot::Screenshot;
use serde::Serialize;

use gatherers2::gameplay::farming::{
    CropCatalog, CropWorkKind, CultivatedField, FieldCrop, FieldFootprint, FieldHarvestState,
    FieldLifecycleStage, FieldSeasonalWorkState,
};
use gatherers2::gameplay::settlement::{
    BelongsToSettlement, player_controlled_settlement_in_world,
};
use gatherers2::gameplay::world::SelectedStartVariant;
use gatherers2::gameplay::world::SettlementSpawnSlot;
use gatherers2::gameplay::world::bootstrap::presets::ProceduralStartPresetRegistry;
use gatherers2::gameplay::world::bootstrap::{
    ProceduralGenerationProvenance, ProceduralGenerationRequestContract,
    ProceduralReviewFarmingSummary, ProceduralReviewSeededField, ProceduralStartPolicyRegistry,
    ProceduralWorldIdentitySummary, ProceduralWorldOverviewSummary, ProceduralWorldRequest,
    ProvenanceGridRect, ScenarioRegistry, StartVariantKind, StartVariantRegistry,
    procedural_review_farming_summary_for_selected_start_variant, resolve_generated_world_manifest,
};
use gatherers2::prelude::*;

const START_VARIANT_ENV: &str = "GATHERERS_START_VARIANT";
const STARTUP_PROBE_STEPS_ENV: &str = "GATHERERS_STARTUP_PROBE_CAPTURE_STEPS";
const SEED_ENV: &str = "GATHERERS_SEED";
const START_POLICY_ENV: &str = "GATHERERS_START_POLICY";

#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct StartupContractProbeCli {
    list_start_variants: bool,
    start_variant: Option<String>,
    seed: Option<String>,
    start_policy: Option<String>,
    capture_steps: Option<u32>,
}

#[derive(Debug, Serialize)]
struct StartupContractProbeSummary {
    selected_start_variant: String,
    start_variant_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    authored_scenario_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    seed: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    world_request: Option<ProceduralWorldRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resolved_landscape_profile_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    generation_request: Option<ProceduralGenerationRequestContract>,
    #[serde(skip_serializing_if = "Option::is_none")]
    generation_summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    world_identity: Option<ProceduralWorldIdentitySummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    world_overview: Option<ProceduralWorldOverviewSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    generation_provenance: Option<ProceduralGenerationProvenance>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rerun_command: Option<String>,
    farming: ProceduralReviewFarmingSummary,
    settlement_count: usize,
    player_settlement_count: usize,
    ai_settlement_count: usize,
    remote_plugin: bool,
    remote_http_plugin: bool,
    remote_methods: Vec<String>,
    screenshot_entities: usize,
}

#[derive(Debug, Serialize)]
struct StartVariantListing {
    id: String,
    label: String,
    description: String,
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    default_seed: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    default_start_policy: Option<StartPolicyListing>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    available_start_policies: Vec<StartPolicyListing>,
    rerun_command: String,
}

#[derive(Debug, Serialize)]
struct StartPolicyListing {
    id: String,
    label: String,
    description: String,
}

fn main() {
    let cli = match parse_startup_contract_probe_cli(std::env::args_os()) {
        Ok(cli) => cli,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };

    if cli.list_start_variants {
        if let Err(error) = print_start_variant_list() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }

    apply_cli_env_overrides(&cli);
    let capture_steps = cli
        .capture_steps
        .unwrap_or_else(read_capture_steps_from_env);

    let mut app = match gatherers2::app::new_app() {
        Ok(app) => app,
        Err(error) => {
            eprintln!(
                "failed to bootstrap startup contract probe: {}",
                gatherers2::app::format_startup_failure(&error)
            );
            std::process::exit(1);
        }
    };
    for _ in 0..capture_steps {
        gatherers2::app::advance_startup_screenshot_capture_frame(&mut app);
    }

    let start_variant_diagnostics = app
        .world()
        .get_resource::<SelectedStartVariant>()
        .map(SelectedStartVariant::diagnostics)
        .expect("startup probe should expose a selected start variant resource");
    let screenshot_entities = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<Screenshot>>()
            .iter(world)
            .count()
    };
    let (settlement_count, player_settlement_count, ai_settlement_count) =
        resolved_settlement_counts(&app, app.world().resource::<SelectedStartVariant>());
    let mut remote_methods = app
        .world()
        .get_resource::<RemoteMethods>()
        .map(RemoteMethods::methods)
        .unwrap_or_default();
    remote_methods.sort_unstable();
    let mut farming = match procedural_review_farming_summary_for_selected_start_variant(
        app.world().resource::<SelectedStartVariant>(),
    ) {
        Ok(summary) => summary,
        Err(error) => {
            eprintln!("failed to summarize startup farming readiness: {error}");
            std::process::exit(1);
        }
    };
    farming.seeded_fields = seeded_field_summaries(app.world_mut());
    let summary = StartupContractProbeSummary {
        selected_start_variant: start_variant_diagnostics.selected_start_variant,
        start_variant_id: start_variant_diagnostics.start_variant_id,
        authored_scenario_id: start_variant_diagnostics.authored_scenario_id,
        seed: start_variant_diagnostics.seed,
        world_request: start_variant_diagnostics.world_request,
        resolved_landscape_profile_id: start_variant_diagnostics.resolved_landscape_profile_id,
        generation_request: start_variant_diagnostics.generation_request,
        generation_summary: start_variant_diagnostics.generation_summary,
        world_identity: start_variant_diagnostics.world_identity,
        world_overview: start_variant_diagnostics.world_overview,
        generation_provenance: start_variant_diagnostics.generation_provenance,
        rerun_command: start_variant_diagnostics.rerun_command,
        farming,
        settlement_count,
        player_settlement_count,
        ai_settlement_count,
        remote_plugin: app.is_plugin_added::<RemotePlugin>(),
        remote_http_plugin: app.is_plugin_added::<RemoteHttpPlugin>(),
        remote_methods,
        screenshot_entities,
    };

    println!(
        "{}",
        serde_json::to_string(&summary)
            .expect("startup contract probe summary should serialize to JSON")
    );
}

fn seeded_field_summaries(world: &mut World) -> Vec<ProceduralReviewSeededField> {
    let Some(player_settlement) = player_controlled_settlement_in_world(world) else {
        return Vec::new();
    };

    let mut state = SystemState::<(
        Option<Res<CropCatalog>>,
        Query<
            (
                &'static BelongsToSettlement,
                &'static FieldCrop,
                &'static FieldFootprint,
                &'static FieldLifecycleStage,
                &'static FieldSeasonalWorkState,
                &'static FieldHarvestState,
            ),
            With<CultivatedField>,
        >,
    )>::new(world);
    let (crop_catalog, fields) = state.get(world);
    let Some(crop_catalog) = crop_catalog.as_deref() else {
        return Vec::new();
    };

    let mut summaries = fields
        .iter()
        .filter(|(belongs_to_settlement, ..)| {
            belongs_to_settlement.settlement() == player_settlement
        })
        .filter_map(
            |(_, crop, footprint, lifecycle_stage, work_state, harvest_state)| {
                let bounds = footprint.bounds()?;
                Some(ProceduralReviewSeededField {
                    crop: crop_catalog.key(crop.0).unwrap_or("<unknown>").to_string(),
                    stage: lifecycle_stage.as_ref().to_string(),
                    area: footprint.area(),
                    bounds: ProvenanceGridRect::from(bounds),
                    active_step: work_state.active_step().map(crop_work_kind_label),
                    completed_steps: work_state
                        .completed_steps()
                        .iter()
                        .map(|step| crop_work_kind_label(*step))
                        .collect(),
                    remaining_harvest_units: harvest_state.remaining_units(),
                })
            },
        )
        .collect::<Vec<_>>();
    summaries.sort_by(|left, right| {
        (left.bounds.y, left.bounds.x, left.crop.as_str()).cmp(&(
            right.bounds.y,
            right.bounds.x,
            right.crop.as_str(),
        ))
    });
    summaries
}

fn crop_work_kind_label(step: CropWorkKind) -> String {
    match step {
        CropWorkKind::Plowing => String::from("plowing"),
        CropWorkKind::Sowing => String::from("sowing"),
        CropWorkKind::Tending => String::from("tending"),
        CropWorkKind::Harvesting => String::from("harvesting"),
        CropWorkKind::Inactive => String::from("inactive"),
    }
}

fn resolved_settlement_counts(
    app: &App,
    selected_start_variant: &SelectedStartVariant,
) -> (usize, usize, usize) {
    let scenario_registry = app.world().resource::<ScenarioRegistry>();
    let generated_manifest;
    let loaded_manifest = match selected_start_variant {
        SelectedStartVariant::AuthoredScenario(scenario_id) => scenario_registry
            .loaded_manifest(scenario_id.as_str())
            .unwrap_or_else(|| {
                panic!(
                    "missing loaded scenario manifest for `{}`",
                    scenario_id.as_str()
                )
            }),
        SelectedStartVariant::ProceduralPreset { world_request, .. } => {
            generated_manifest =
                resolve_generated_world_manifest(world_request).unwrap_or_else(|error| {
                    panic!(
                        "failed to resolve generated manifest for startup probe summary: {error}"
                    )
                });
            &generated_manifest
        }
    };
    let player_count = loaded_manifest
        .settlements
        .iter()
        .filter(|settlement| settlement.spawn_slot == SettlementSpawnSlot(0))
        .count();
    let ai_count = loaded_manifest
        .settlements
        .len()
        .saturating_sub(player_count);

    (loaded_manifest.settlements.len(), player_count, ai_count)
}

fn parse_startup_contract_probe_cli(
    args: impl IntoIterator<Item = OsString>,
) -> Result<StartupContractProbeCli, String> {
    let mut args = args.into_iter();
    let _program = args.next();
    let mut cli = StartupContractProbeCli::default();

    while let Some(arg) = args.next() {
        match arg.to_string_lossy().as_ref() {
            "--list-start-variants" => cli.list_start_variants = true,
            "--start-variant" => {
                let Some(value) = args.next() else {
                    return Err(String::from("missing value for --start-variant"));
                };
                cli.start_variant = Some(value.to_string_lossy().into_owned());
            }
            "--seed" => {
                let Some(value) = args.next() else {
                    return Err(String::from("missing value for --seed"));
                };
                cli.seed = Some(value.to_string_lossy().into_owned());
            }
            "--start-policy" => {
                let Some(value) = args.next() else {
                    return Err(String::from("missing value for --start-policy"));
                };
                cli.start_policy = Some(value.to_string_lossy().into_owned());
            }
            "--steps" => {
                let Some(value) = args.next() else {
                    return Err(String::from("missing value for --steps"));
                };
                let capture_steps = value
                    .to_string_lossy()
                    .parse::<u32>()
                    .map_err(|_| String::from("expected --steps to be a non-negative integer"))?;
                cli.capture_steps = Some(capture_steps);
            }
            flag if flag.starts_with("--") => {
                return Err(format!(
                    "unknown argument `{flag}`; expected --list-start-variants, --start-variant <id>, --seed <value>, --start-policy <id>, or --steps <count>"
                ));
            }
            value => {
                return Err(format!(
                    "unexpected positional argument `{value}`; startup_contract_probe accepts flags only"
                ));
            }
        }
    }

    if cli.list_start_variants
        && (cli.start_variant.is_some()
            || cli.seed.is_some()
            || cli.start_policy.is_some()
            || cli.capture_steps.is_some())
    {
        return Err(String::from(
            "`--list-start-variants` does not accept --start-variant, --seed, --start-policy, or --steps",
        ));
    }

    Ok(cli)
}

fn apply_cli_env_overrides(cli: &StartupContractProbeCli) {
    // This probe applies overrides before the Bevy app starts and before any worker threads exist.
    if let Some(start_variant) = &cli.start_variant {
        unsafe { std::env::set_var(START_VARIANT_ENV, start_variant) };
    }
    if let Some(seed) = &cli.seed {
        unsafe { std::env::set_var(SEED_ENV, seed) };
    }
    if let Some(start_policy) = &cli.start_policy {
        unsafe { std::env::set_var(START_POLICY_ENV, start_policy) };
    }
    if let Some(capture_steps) = cli.capture_steps {
        unsafe { std::env::set_var(STARTUP_PROBE_STEPS_ENV, capture_steps.to_string()) };
    }
}

fn read_capture_steps_from_env() -> u32 {
    std::env::var(STARTUP_PROBE_STEPS_ENV)
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or_default()
}

fn print_start_variant_list() -> Result<(), String> {
    let registry = StartVariantRegistry::try_shared().map_err(|error| {
        format!("failed to load start variant registry for startup probe: {error}")
    })?;
    let preset_registry = ProceduralStartPresetRegistry::try_shared()
        .map_err(|error| format!("failed to load procedural start presets for listing: {error}"))?;
    let start_policy_registry = ProceduralStartPolicyRegistry::try_shared().map_err(|error| {
        format!("failed to load procedural start policies for listing: {error}")
    })?;

    let listings = registry
        .ordered_ids()
        .map(|id| {
            let entry = registry
                .entry(id)
                .expect("ordered start variant ids must have registry entries");
            match entry.kind() {
                StartVariantKind::AuthoredScenario => {
                    let variant = SelectedStartVariant::authored_scenario(id);
                    StartVariantListing {
                        id: id.to_string(),
                        label: entry.label().to_string(),
                        description: entry.description().to_string(),
                        kind: String::from("authored_scenario"),
                        default_seed: None,
                        default_start_policy: None,
                        available_start_policies: Vec::new(),
                        rerun_command: variant.rerun_command(),
                    }
                }
                StartVariantKind::ProceduralPreset => {
                    let preset = preset_registry
                        .preset(id)
                        .expect("listed procedural start variant must resolve to a preset");
                    let default_seed = preset.default_seed();
                    let variant = SelectedStartVariant::procedural_preset(id, default_seed);
                    StartVariantListing {
                        id: id.to_string(),
                        label: entry.label().to_string(),
                        description: entry.description().to_string(),
                        kind: String::from("procedural_preset"),
                        default_seed: Some(default_seed),
                        default_start_policy: Some(StartPolicyListing {
                            id: preset.start_policy().id().to_string(),
                            label: preset.start_policy().label().to_string(),
                            description: preset.start_policy().description().to_string(),
                        }),
                        available_start_policies: start_policy_registry
                            .ordered_ids()
                            .map(|policy_id| {
                                let policy = start_policy_registry
                                    .policy(policy_id)
                                    .expect("ordered policy ids must resolve");
                                StartPolicyListing {
                                    id: policy.id().to_string(),
                                    label: policy.label().to_string(),
                                    description: policy.description().to_string(),
                                }
                            })
                            .collect(),
                        rerun_command: variant.rerun_command(),
                    }
                }
            }
        })
        .collect::<Vec<_>>();

    println!(
        "{}",
        serde_json::to_string_pretty(&listings)
            .map_err(|error| format!("failed to serialize start variant listing: {error}"))?
    );
    Ok(())
}
