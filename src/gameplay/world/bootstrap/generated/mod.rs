mod opening;
mod resources;
mod siting;
mod topology;
mod validation;
mod wildlife;

use super::assets::ScenarioLoadError;
use super::contracts::{ScenarioEcologyMetadata, sort_authored_tags};
use super::layout::{GeneratedMacroLayout, GeneratedResourceBandKind};
use super::loaded::{LoadedScenarioManifest, resolve_loaded_owned_scenario_manifest};
use super::owned::{
    OwnedScenarioDefinition, OwnedScenarioSettlementDefinition, OwnedSettlementBootstrapPolicySpec,
    OwnedSettlementCandidateSpec, OwnedSpawnRegionSpec, OwnedWorldPointOfInterestSpec,
    OwnedWorldRegionConnectionSpec, OwnedWorldRegionSpec,
};
use super::pacing_benchmarks;
use super::presets::{
    ProceduralEcologyPacingBundle, ProceduralStartPreset, ProceduralStartPresetRegistry,
};
use super::provenance::{
    ProceduralEcologyPacingDetail, ProceduralGenerationProvenance, ProceduralGenerationStage,
    ProceduralOpeningViabilityGuardrailDetail, ProceduralResourceBandPacingDetail,
    ProceduralSettlementBootstrapPolicyDetail, ProceduralSettlementCandidateDetail,
    ProceduralStartPolicyKind, ProceduralWildlifeFamilyPacingDetail,
    ProceduralWildlifeMixPacingDetail, ProceduralWildlifeSpeciesPacingDetail,
    ProceduralWorldContractDetail, ProceduralWorldPointOfInterestDetail,
    ProceduralWorldRegionConnectionDetail, ProceduralWorldRegionDetail, ProceduralWorldRequest,
    ProvenanceGridPosition, ProvenanceGridRect,
};
use super::spec::{ScenarioSettlementControlKind, SettlementBootstrapRole};
use super::start_policies::{ProceduralStartPolicy, ProceduralStartPolicyRegistry};
use super::starter_templates::StarterSettlementTemplateRegistry;
use super::topology_bundles::ProceduralRegionGraphSkeleton;
use crate::gameplay::catalog::load_gameplay_catalogs_from_assets;
use crate::gameplay::construction::prelude::ConstructionCatalog;
use crate::gameplay::economy::{NodeCatalog, ResourceCatalog};
use crate::gameplay::testing::performance::{
    PerfTimingScope, increment_perf_counter, record_perf_counter,
};
use crate::gameplay::world::{SpawnRegionRegistry, TerrainRegistry, WildlifeSpeciesRegistry};
use crate::prelude::*;

const PROCGEN_STARTUP_METRIC_GROUP: &str = "ProceduralGenerationStartup";

pub fn resolve_generated_preset_manifest(
    preset_id: &str,
) -> Result<LoadedScenarioManifest, ScenarioLoadError> {
    let preset_registry = ProceduralStartPresetRegistry::try_shared().map_err(|error| {
        ScenarioLoadError::CatalogLoadFailed {
            message: format!("procedural start preset registry: {error}").into_boxed_str(),
        }
    })?;
    let preset = preset_by_id(preset_registry, preset_id)?;

    resolve_generated_world_manifest(&preset.world_request(preset.default_seed()))
}

pub fn resolve_generated_preset_manifest_with_seed(
    preset_id: &str,
    seed: u64,
) -> Result<LoadedScenarioManifest, ScenarioLoadError> {
    let preset_registry = ProceduralStartPresetRegistry::try_shared().map_err(|error| {
        ScenarioLoadError::CatalogLoadFailed {
            message: format!("procedural start preset registry: {error}").into_boxed_str(),
        }
    })?;
    let preset = preset_by_id(preset_registry, preset_id)?;

    resolve_generated_world_manifest(&preset.world_request(seed))
}

pub fn resolve_generated_world_manifest(
    world_request: &ProceduralWorldRequest,
) -> Result<LoadedScenarioManifest, ScenarioLoadError> {
    let _resolve_scope = PerfTimingScope::start(
        PROCGEN_STARTUP_METRIC_GROUP,
        "resolve_generated_world_manifest",
    );
    let catalogs = load_gameplay_catalogs_from_assets().map_err(|error| {
        ScenarioLoadError::CatalogLoadFailed {
            message: error.to_string().into_boxed_str(),
        }
    })?;
    let terrain_registry =
        TerrainRegistry::try_shared().map_err(|error| ScenarioLoadError::CatalogLoadFailed {
            message: format!("terrain registry: {error}").into_boxed_str(),
        })?;
    let wildlife_registry = WildlifeSpeciesRegistry::try_shared().map_err(|error| {
        ScenarioLoadError::CatalogLoadFailed {
            message: format!("wildlife registry: {error}").into_boxed_str(),
        }
    })?;
    let spawn_region_registry = SpawnRegionRegistry::try_shared().map_err(|error| {
        ScenarioLoadError::CatalogLoadFailed {
            message: format!("spawn region registry: {error}").into_boxed_str(),
        }
    })?;
    let preset_registry = ProceduralStartPresetRegistry::try_shared().map_err(|error| {
        ScenarioLoadError::CatalogLoadFailed {
            message: format!("procedural start preset registry: {error}").into_boxed_str(),
        }
    })?;
    let start_policy_registry = ProceduralStartPolicyRegistry::try_shared().map_err(|error| {
        ScenarioLoadError::CatalogLoadFailed {
            message: format!("procedural start policy registry: {error}").into_boxed_str(),
        }
    })?;
    let starter_template_registry =
        StarterSettlementTemplateRegistry::try_shared().map_err(|error| error.clone())?;
    let context = GeneratedPresetResolutionContext {
        construction_catalog: &catalogs.construction_catalog,
        node_catalog: &catalogs.node_catalog,
        resource_catalog: &catalogs.resource_catalog,
        start_policy_registry,
        starter_template_registry,
        terrain_registry,
        wildlife_registry,
        spawn_region_registry,
    };
    let preset = preset_by_id(preset_registry, world_request.world_selection_id())?;
    let start_policy =
        start_policy_by_request(preset_registry, start_policy_registry, world_request)?;
    resolve_generated_manifest_from_request(
        preset,
        start_policy,
        world_request,
        world_request.requested_seed,
        &context,
    )
}

fn preset_by_id<'a>(
    preset_registry: &'a ProceduralStartPresetRegistry,
    preset_id: &str,
) -> Result<&'a ProceduralStartPreset, ScenarioLoadError> {
    let path = procedural_preset_path(preset_id);

    preset_registry
        .preset(preset_id)
        .ok_or_else(|| ScenarioLoadError::InvalidDefinition {
            scenario_id: preset_id.to_string().into_boxed_str(),
            path: path.into_boxed_str(),
            reason: "unknown procedural preset id".into(),
        })
}

struct GeneratedPresetResolutionContext<'a> {
    construction_catalog: &'a ConstructionCatalog,
    node_catalog: &'a NodeCatalog,
    resource_catalog: &'a ResourceCatalog,
    start_policy_registry: &'a ProceduralStartPolicyRegistry,
    starter_template_registry: &'a StarterSettlementTemplateRegistry,
    terrain_registry: &'a TerrainRegistry,
    wildlife_registry: &'a WildlifeSpeciesRegistry,
    spawn_region_registry: &'a SpawnRegionRegistry,
}

fn start_policy_by_request<'a>(
    preset_registry: &'a ProceduralStartPresetRegistry,
    start_policy_registry: &'a ProceduralStartPolicyRegistry,
    world_request: &ProceduralWorldRequest,
) -> Result<&'a ProceduralStartPolicy, ScenarioLoadError> {
    match world_request.start_policy.kind {
        ProceduralStartPolicyKind::AuthoredAsset => start_policy_registry
            .policy(world_request.start_policy.policy_id.as_ref())
            .ok_or_else(|| ScenarioLoadError::InvalidDefinition {
                scenario_id: world_request.world.selection_id.clone(),
                path: procedural_preset_path(world_request.world.selection_id.as_ref())
                    .into_boxed_str(),
                reason: format!(
                    "unknown procedural start policy `{}`",
                    world_request.start_policy.policy_id
                )
                .into_boxed_str(),
            }),
        ProceduralStartPolicyKind::CompatibilityPreset => Ok(preset_by_id(
            preset_registry,
            world_request.start_policy.policy_id.as_ref(),
        )?
        .start_policy()),
    }
}

fn resolve_generated_manifest_from_request(
    preset: &ProceduralStartPreset,
    start_policy: &ProceduralStartPolicy,
    world_request: &ProceduralWorldRequest,
    seed: u64,
    context: &GeneratedPresetResolutionContext<'_>,
) -> Result<LoadedScenarioManifest, ScenarioLoadError> {
    let path = procedural_preset_path(preset.id());
    let retry_policy = preset.retry_policy();
    let mut last_failure = None;
    record_perf_counter(PROCGEN_STARTUP_METRIC_GROUP, "validation_failures_total", 0);
    let request_contract =
        preset.generation_request_contract_from_world_request(world_request.clone());

    for attempt_index in 0..retry_policy.max_attempts() {
        increment_perf_counter(PROCGEN_STARTUP_METRIC_GROUP, "attempts_total");
        let Some(_attempt_seed) = retry_policy.attempt_seed(seed, attempt_index) else {
            return Err(ScenarioLoadError::GeneratedStartValidationFailed {
                preset_id: preset.id().into(),
                seed,
                attempts: u32::from(attempt_index),
                last_seed: seed,
                last_attempt_provenance: Box::new(
                    request_contract
                        .for_attempt(attempt_index.saturating_sub(1))
                        .unwrap_or_else(|| {
                            request_contract
                                .for_attempt(0)
                                .expect("first attempt provenance should exist")
                        }),
                ),
                reason: format!(
                    "retry policy overflowed while deriving attempt seed {}",
                    u32::from(attempt_index) + 1
                )
                .into_boxed_str(),
            });
        };
        let attempt_provenance = request_contract
            .for_attempt(attempt_index)
            .expect("validated retry attempt should derive provenance");
        let generated =
            generate_preset_definition(preset, start_policy, attempt_provenance.clone(), context)?;
        let mut manifest = {
            let _scope =
                PerfTimingScope::start(PROCGEN_STARTUP_METRIC_GROUP, "resolve_loaded_manifest");
            resolve_loaded_owned_scenario_manifest(
                preset.id(),
                &path,
                generated.definition,
                context.resource_catalog,
                context.node_catalog,
            )?
        };
        let settlement_position = manifest
            .settlements
            .iter()
            .find(|settlement| {
                settlement.control == ScenarioSettlementControlKind::PlayerControlled
            })
            .map(|settlement| settlement.position)
            .ok_or_else(|| ScenarioLoadError::InvalidDefinition {
                scenario_id: preset.id().into(),
                path: path.clone().into_boxed_str(),
                reason: "generated manifest missing player-controlled settlement".into(),
            })?;
        for warning in
            pacing_benchmarks::evaluate_generated_manifest_pacing(&manifest, settlement_position)
        {
            manifest.push_generation_diagnostic(
                ProceduralGenerationStage::Diagnostics,
                format!("pacing `{}`: {}", warning.metric, warning.message),
            );
        }

        let validation_result = {
            let _scope = PerfTimingScope::start(PROCGEN_STARTUP_METRIC_GROUP, "validation");
            validation::validate_generated_preset_manifest(validation::ValidationStageInput {
                preset,
                start_policy,
                manifest: &manifest,
                macro_layout: &generated.macro_layout,
                construction_catalog: context.construction_catalog,
                node_catalog: context.node_catalog,
                terrain_registry: context.terrain_registry,
            })
        };

        match validation_result {
            Ok(()) => return Ok(manifest),
            Err(reason) => {
                increment_perf_counter(PROCGEN_STARTUP_METRIC_GROUP, "validation_failures_total");
                last_failure = Some((attempt_provenance, reason));
            }
        }
    }

    let (last_attempt_provenance, reason) = last_failure
        .expect("retry policy validation should reject presets without at least one attempt");
    Err(ScenarioLoadError::GeneratedStartValidationFailed {
        preset_id: preset.id().into(),
        seed,
        attempts: u32::from(retry_policy.max_attempts()),
        last_seed: last_attempt_provenance.attempt_seed,
        last_attempt_provenance: Box::new(last_attempt_provenance),
        reason,
    })
}

struct GeneratedPresetDefinition {
    definition: OwnedScenarioDefinition,
    macro_layout: GeneratedMacroLayout,
}

fn generate_preset_definition(
    preset: &ProceduralStartPreset,
    start_policy: &ProceduralStartPolicy,
    mut provenance: ProceduralGenerationProvenance,
    context: &GeneratedPresetResolutionContext<'_>,
) -> Result<GeneratedPresetDefinition, ScenarioLoadError> {
    let path = procedural_preset_path(preset.id());
    let landscape_profile = preset.resolved_landscape_profile(
        provenance.request.requested_seed(),
        provenance.attempt_index,
    );
    let ecology_pacing = &landscape_profile.ecology_pacing_bundle;
    let topology = {
        let _scope = PerfTimingScope::start(PROCGEN_STARTUP_METRIC_GROUP, "topology");
        topology::run_topology_stage(topology::TopologyStageInput {
            preset,
            requested_seed: provenance.request.requested_seed(),
            attempt_index: provenance.attempt_index,
            stage_seed: provenance
                .stream_seed(ProceduralGenerationStage::Topology)
                .expect("topology stream should exist in generation provenance"),
            terrain_registry: context.terrain_registry,
        })
    };
    provenance.set_topology_detail(topology.detail.clone());
    provenance.set_ecology_pacing_detail(ecology_pacing_detail(
        ecology_pacing,
        context.wildlife_registry,
    ));
    let siting = {
        let _scope = PerfTimingScope::start(PROCGEN_STARTUP_METRIC_GROUP, "siting");
        siting::run_siting_stage(siting::SitingStageInput {
            preset,
            start_policy,
            requested_seed: provenance.request.requested_seed(),
            attempt_index: provenance.attempt_index,
            macro_layout: &topology.macro_layout,
            stage_seed: provenance
                .stream_seed(ProceduralGenerationStage::Siting)
                .expect("siting stream should exist in generation provenance"),
            spawn_region_registry: context.spawn_region_registry,
            scenario_path: &path,
        })?
    };
    provenance.set_siting_detail(siting.detail.clone());
    let settlement = opening::synthesize_opening_settlement(opening::OpeningSynthesisInput {
        preset_id: preset.id(),
        scenario_path: &path,
        start_policy,
        starter_template_registry: context.starter_template_registry,
        settlement_position: siting.settlement_position,
        placement_variant: siting.placement_variant,
    })?;
    let resources = {
        let _scope = PerfTimingScope::start(PROCGEN_STARTUP_METRIC_GROUP, "resources");
        resources::run_resource_stage(resources::ResourcesStageInput {
            ecology_pacing,
            macro_layout: &topology.macro_layout,
            stage_seed: provenance
                .stream_seed(ProceduralGenerationStage::Resources)
                .expect("resources stream should exist in generation provenance"),
            settlement_position: siting.settlement_position,
        })
    };
    let wildlife = {
        let _scope = PerfTimingScope::start(PROCGEN_STARTUP_METRIC_GROUP, "wildlife");
        let mut occupied_positions = resources
            .resource_nodes
            .iter()
            .map(|node| node.position)
            .collect::<Vec<_>>();
        occupied_positions.extend(settlement.buildings.iter().map(|b| b.position));
        occupied_positions.extend(settlement.sites.iter().map(|s| s.position));
        occupied_positions.extend(settlement.storage_anchors.iter().map(|a| a.position));
        wildlife::run_wildlife_stage(wildlife::WildlifeStageInput {
            ecology_pacing,
            macro_layout: &topology.macro_layout,
            stage_seed: provenance
                .stream_seed(ProceduralGenerationStage::Wildlife)
                .expect("wildlife stream should exist in generation provenance"),
            wildlife_registry: context.wildlife_registry,
            occupied_positions,
        })
    };
    provenance.set_wildlife_detail(wildlife.detail.clone());
    let mut definition = OwnedScenarioDefinition::new(
        preset.map_name.as_ref(),
        preset.starting_season,
        topology.macro_layout.map_dimensions,
        topology.macro_layout.starter_clearing,
    );
    definition.ecology_metadata = Some(ScenarioEcologyMetadata {
        biome: ecology_pacing.metadata.biome.to_string(),
        climate: ecology_pacing.metadata.climate.to_string(),
        tags: ecology_pacing
            .metadata
            .tags
            .iter()
            .map(|tag| tag.to_string())
            .collect(),
    });
    let (settlements, settlement_bindings, spawn_regions) =
        materialize_generated_settlements(MaterializedGeneratedSettlementsInput {
            preset,
            scenario_path: &path,
            player_settlement: settlement,
            siting: &siting,
            player_start_policy: start_policy,
            start_policy_registry: context.start_policy_registry,
            starter_template_registry: context.starter_template_registry,
            spawn_region_registry: context.spawn_region_registry,
        })?;
    let world_contract = generated_world_contract_specs(
        &topology.macro_layout,
        &topology.region_graph_skeleton,
        &siting,
        &settlement_bindings,
        ecology_pacing.metadata.tags.as_ref(),
        start_policy,
        context.start_policy_registry,
    );
    definition.world_regions = world_contract.regions.into();
    definition.region_connections = world_contract.connections.into();
    definition.world_points_of_interest = world_contract.points_of_interest.into();
    definition.settlement_candidates = world_contract.settlement_candidates.into();
    definition.world_tags = world_contract.world_tags.into();
    provenance.set_world_contract_detail(generated_world_contract_detail(&definition));
    definition.terrain_features = topology.terrain_features.into();
    definition.spawn_regions = spawn_regions.into();
    definition.resource_nodes = resources.resource_nodes.into();
    definition.wildlife_spawns = wildlife.wildlife_spawns.into();
    definition.settlements = settlements.into();
    {
        let _scope = PerfTimingScope::start(PROCGEN_STARTUP_METRIC_GROUP, "diagnostics");
        for diagnostic in siting.diagnostics.iter() {
            provenance.push_diagnostic(ProceduralGenerationStage::Siting, diagnostic.clone());
        }
        for diagnostic in resources.diagnostics.iter() {
            provenance.push_diagnostic(ProceduralGenerationStage::Resources, diagnostic.clone());
        }
    }
    definition.generation_provenance = Some(provenance);

    Ok(GeneratedPresetDefinition {
        definition,
        macro_layout: topology.macro_layout,
    })
}

struct GeneratedWorldContractSpecs {
    regions: Vec<OwnedWorldRegionSpec>,
    connections: Vec<OwnedWorldRegionConnectionSpec>,
    points_of_interest: Vec<OwnedWorldPointOfInterestSpec>,
    settlement_candidates: Vec<OwnedSettlementCandidateSpec>,
    world_tags: Vec<Box<str>>,
}

#[derive(Clone)]
struct GeneratedSettlementBinding {
    candidate_id: Box<str>,
    settlement_id: crate::gameplay::settlement::SettlementId,
    control: ScenarioSettlementControlKind,
    bootstrap_policy: OwnedSettlementBootstrapPolicySpec,
}

fn generated_world_contract_detail(
    definition: &OwnedScenarioDefinition,
) -> ProceduralWorldContractDetail {
    ProceduralWorldContractDetail {
        regions: definition
            .world_regions
            .iter()
            .map(|region| ProceduralWorldRegionDetail {
                id: region.id.clone(),
                name: region.name.clone(),
                kind: region.kind.clone(),
                area: ProvenanceGridRect::from(region.area),
                tags: region.tags.iter().cloned().collect::<Vec<_>>().into(),
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
        region_connections: definition
            .region_connections
            .iter()
            .map(|connection| ProceduralWorldRegionConnectionDetail {
                from_region_id: connection.from_region_id.clone(),
                to_region_id: connection.to_region_id.clone(),
                kind: connection.kind.clone(),
                tags: connection.tags.iter().cloned().collect::<Vec<_>>().into(),
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
        points_of_interest: definition
            .world_points_of_interest
            .iter()
            .map(|point| ProceduralWorldPointOfInterestDetail {
                id: point.id.clone(),
                name: point.name.clone(),
                kind: point.kind.clone(),
                position: ProvenanceGridPosition::from(point.position),
                tags: point.tags.iter().cloned().collect::<Vec<_>>().into(),
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
        settlement_candidates: definition
            .settlement_candidates
            .iter()
            .map(|candidate| ProceduralSettlementCandidateDetail {
                id: candidate.id.clone(),
                name: candidate.name.clone(),
                settlement_id: candidate.settlement_id.map(|id| id.raw()),
                region_id: candidate.region_id.clone(),
                position: ProvenanceGridPosition::from(candidate.position),
                area: ProvenanceGridRect::from(candidate.area),
                control: format!("{:?}", candidate.control).into_boxed_str(),
                bootstrap_policy: candidate.bootstrap_policy.as_ref().map(|policy| {
                    ProceduralSettlementBootstrapPolicyDetail {
                        policy_id: policy.policy_id.clone(),
                        policy_label: policy.policy_label.clone(),
                        role: policy.role.to_string().into_boxed_str(),
                        population_band: policy.population_band.to_string().into_boxed_str(),
                        starter_template_id: policy.starter_template_id.clone(),
                        household_count: policy.household_count,
                        citizen_count: policy.citizen_count,
                        starter_structure_kinds: policy
                            .starter_structure_kinds
                            .iter()
                            .cloned()
                            .collect::<Vec<_>>()
                            .into(),
                        starter_site_targets: policy
                            .starter_site_targets
                            .iter()
                            .cloned()
                            .collect::<Vec<_>>()
                            .into(),
                        stock_posture: policy.stock_posture.to_string().into_boxed_str(),
                        bootstrap_tags: policy
                            .bootstrap_tags
                            .iter()
                            .cloned()
                            .collect::<Vec<_>>()
                            .into(),
                    }
                }),
                selected_start: candidate.selected_start,
                tags: candidate.tags.iter().cloned().collect::<Vec<_>>().into(),
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
        world_tags: definition
            .world_tags
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .into(),
    }
}

struct MaterializedGeneratedSettlementsInput<'a> {
    preset: &'a ProceduralStartPreset,
    scenario_path: &'a str,
    player_settlement: OwnedScenarioSettlementDefinition,
    siting: &'a siting::SitingStageOutput,
    player_start_policy: &'a ProceduralStartPolicy,
    start_policy_registry: &'a ProceduralStartPolicyRegistry,
    starter_template_registry: &'a StarterSettlementTemplateRegistry,
    spawn_region_registry: &'a crate::gameplay::world::SpawnRegionRegistry,
}

fn materialize_generated_settlements(
    input: MaterializedGeneratedSettlementsInput<'_>,
) -> Result<
    (
        Vec<OwnedScenarioSettlementDefinition>,
        Vec<GeneratedSettlementBinding>,
        Vec<OwnedSpawnRegionSpec>,
    ),
    ScenarioLoadError,
> {
    let mut settlements = Vec::with_capacity(input.siting.settlement_candidates.len());
    let mut bindings = Vec::with_capacity(input.siting.settlement_candidates.len());
    let mut spawn_regions = input.siting.spawn_regions.clone();

    let player_binding = input
        .siting
        .settlement_candidates
        .iter()
        .find(|candidate| candidate.selected_start)
        .map(|candidate| GeneratedSettlementBinding {
            candidate_id: candidate.id.clone(),
            settlement_id: input.player_settlement.id,
            control: ScenarioSettlementControlKind::PlayerControlled,
            bootstrap_policy: settlement_bootstrap_policy(
                candidate,
                input.player_start_policy,
                input.start_policy_registry,
            ),
        })
        .unwrap_or_else(|| GeneratedSettlementBinding {
            candidate_id: Box::<str>::from("player_settlement_selected_start"),
            settlement_id: input.player_settlement.id,
            control: ScenarioSettlementControlKind::PlayerControlled,
            bootstrap_policy: settlement_bootstrap_policy_fallback(input.player_start_policy),
        });
    settlements.push(
        input
            .player_settlement
            .with_bootstrap_policy(player_binding.bootstrap_policy.clone()),
    );
    bindings.push(player_binding);

    let mut next_settlement_id = 2_u64;
    let mut next_spawn_slot = 1_u8;
    for candidate in input
        .siting
        .settlement_candidates
        .iter()
        .filter(|candidate| !candidate.selected_start)
    {
        let (start_policy, bootstrap_policy) = settlement_bootstrap_policy_definition(
            candidate,
            input.player_start_policy,
            input.start_policy_registry,
        );
        let settlement_id = crate::gameplay::settlement::SettlementId::new(next_settlement_id);
        let spawn_slot = crate::gameplay::world::SettlementSpawnSlot(next_spawn_slot);
        let settlement =
            opening::synthesize_bootstrap_settlement(opening::BootstrapSettlementSynthesisInput {
                scenario_id: input.preset.id(),
                scenario_path: input.scenario_path,
                start_policy,
                starter_template_registry: input.starter_template_registry,
                settlement_id,
                settlement_name: candidate.name.as_ref(),
                control: ScenarioSettlementControlKind::AiControlled,
                preferred_anchor: candidate.position,
                placement_region: candidate.area,
                spawn_slot,
                placement_seed_key: candidate.id.as_ref(),
            })?
            .with_bootstrap_policy(bootstrap_policy.clone());
        settlements.push(settlement);
        bindings.push(GeneratedSettlementBinding {
            candidate_id: candidate.id.clone(),
            settlement_id,
            control: ScenarioSettlementControlKind::AiControlled,
            bootstrap_policy,
        });
        spawn_regions.push(OwnedSpawnRegionSpec::new(
            format!("{} Start Region", candidate.name).into_boxed_str(),
            input.spawn_region_registry.settlement_start(),
            candidate.area,
            Some(spawn_slot),
        ));
        next_settlement_id += 1;
        next_spawn_slot = next_spawn_slot.saturating_add(1);
    }

    Ok((settlements, bindings, spawn_regions))
}

fn generated_world_contract_specs(
    macro_layout: &GeneratedMacroLayout,
    region_graph_skeleton: &ProceduralRegionGraphSkeleton,
    siting: &siting::SitingStageOutput,
    settlement_bindings: &[GeneratedSettlementBinding],
    ecology_tags: &[Box<str>],
    player_start_policy: &ProceduralStartPolicy,
    start_policy_registry: &ProceduralStartPolicyRegistry,
) -> GeneratedWorldContractSpecs {
    let mut regions = Vec::new();
    regions.extend(region_graph_skeleton.regions.iter().map(|region| {
        OwnedWorldRegionSpec::new(
            region.id.as_ref(),
            region.name.as_ref(),
            region.role.as_ref(),
            region.area,
        )
        .with_tags(owned_graph_tags(
            region
                .tags
                .iter()
                .map(|tag| tag.as_ref())
                .chain(["region_graph_skeleton", region.scale_band.as_ref()]),
        ))
    }));
    regions.push(
        OwnedWorldRegionSpec::new(
            "starter_clearing",
            "Starter Clearing",
            "starter_clearing",
            macro_layout.starter_clearing,
        )
        .with_tags(owned_tags(["opening", "generated"])),
    );
    regions.extend(macro_layout.buildable_plateaus.iter().map(|plateau| {
        OwnedWorldRegionSpec::new(
            stable_contract_id("buildable_plateau", plateau.name.as_ref()),
            plateau.name.as_ref(),
            "buildable_plateau",
            plateau.area,
        )
        .with_tags(owned_tags(["settlement_candidate", "generated"]))
    }));
    regions.extend(macro_layout.topology_regions.iter().map(|region| {
        OwnedWorldRegionSpec::new(
            region.id.clone(),
            region.name.as_ref(),
            region.kind.to_string(),
            region.area,
        )
        .with_tags(owned_tags(
            region
                .tags
                .iter()
                .map(|tag| tag.as_ref())
                .chain(["topology", "generated"]),
        ))
    }));
    regions.extend(macro_layout.watercourse.regions.iter().map(|region| {
        OwnedWorldRegionSpec::new(
            stable_contract_id("watercourse", region.name.as_ref()),
            region.name.as_ref(),
            "watercourse",
            region.footprint,
        )
        .with_tags(owned_tags([
            "water",
            macro_layout.watercourse.family_id.as_ref(),
            macro_layout.watercourse.archetype_id.as_ref(),
        ]))
    }));
    regions.extend(macro_layout.forest_masses.iter().map(|mass| {
        OwnedWorldRegionSpec::new(
            stable_contract_id("forest", mass.name.as_ref()),
            mass.name.as_ref(),
            "forest_mass",
            mass.scenic_area,
        )
        .with_tags(owned_tags(["forest", "ecology"]))
    }));
    regions.extend(macro_layout.traversal_corridors.iter().map(|corridor| {
        OwnedWorldRegionSpec::new(
            stable_contract_id("corridor", corridor.name.as_ref()),
            corridor.name.as_ref(),
            "traversal_corridor",
            corridor.area,
        )
        .with_tags(owned_tags(["travel", "region_connection"]))
    }));
    regions.extend(macro_layout.region_corridors.iter().map(|corridor| {
        OwnedWorldRegionSpec::new(
            corridor.id.clone(),
            corridor.name.as_ref(),
            "region_corridor",
            corridor.area,
        )
        .with_tags(owned_tags(
            corridor
                .tags
                .iter()
                .map(|tag| tag.as_ref())
                .chain(["travel", "region_graph_corridor"]),
        ))
    }));
    regions.extend(macro_layout.mineral_landmarks.iter().flat_map(|family| {
        family.regions.iter().map(|region| {
            OwnedWorldRegionSpec::new(
                stable_contract_id("landmark_region", region.name.as_ref()),
                region.name.as_ref(),
                "landmark_region",
                region.footprint,
            )
            .with_tags(owned_tags([
                "landmark",
                "material_front",
                family.family_id.as_ref(),
                family.archetype_id.as_ref(),
            ]))
        })
    }));
    regions.extend(macro_layout.spawn_regions.iter().map(|region| {
        OwnedWorldRegionSpec::new(
            spawn_region_contract_id(region),
            region.name.as_ref(),
            "spawn_region",
            region.area,
        )
        .with_tags(owned_tags(region.slot().map_or_else(
            || vec!["wildlife_habitat", "spawn_region"],
            |slot| {
                vec![
                    "settlement_candidate",
                    "spawn_region",
                    settlement_slot_tag(slot),
                ]
            },
        )))
    }));

    let mut connections = Vec::new();
    connections.extend(region_graph_skeleton.connections.iter().map(|connection| {
        OwnedWorldRegionConnectionSpec::new(
            connection.from_region_id.as_ref(),
            connection.to_region_id.as_ref(),
            connection.intent.as_ref(),
        )
        .with_tags(owned_graph_tags(
            connection
                .tags
                .iter()
                .map(|tag| tag.as_ref())
                .chain(["region_graph_skeleton"]),
        ))
    }));
    connections.extend(macro_layout.traversal_corridors.iter().map(|corridor| {
        OwnedWorldRegionConnectionSpec::new(
            "starter_clearing",
            stable_contract_id("corridor", corridor.name.as_ref()),
            "traversal",
        )
        .with_tags(owned_tags(["generated", "opening_route"]))
    }));
    connections.extend(macro_layout.region_corridors.iter().flat_map(|corridor| {
        [
            OwnedWorldRegionConnectionSpec::new(
                corridor.from_region_id.clone(),
                corridor.id.clone(),
                corridor.kind.to_string(),
            )
            .with_tags(owned_tags(
                corridor
                    .tags
                    .iter()
                    .map(|tag| tag.as_ref())
                    .chain(["generated", "region_graph_corridor"]),
            )),
            OwnedWorldRegionConnectionSpec::new(
                corridor.id.clone(),
                corridor.to_region_id.clone(),
                corridor.kind.to_string(),
            )
            .with_tags(owned_tags(
                corridor
                    .tags
                    .iter()
                    .map(|tag| tag.as_ref())
                    .chain(["generated", "region_graph_corridor"]),
            )),
        ]
    }));
    connections.extend(macro_layout.spawn_regions.iter().map(|region| {
        OwnedWorldRegionConnectionSpec::new(
            "starter_clearing",
            spawn_region_contract_id(region),
            "spawn_access",
        )
        .with_tags(owned_tags(["generated"]))
    }));
    connections.extend(macro_layout.mineral_landmarks.iter().flat_map(|family| {
        family.regions.iter().map(|region| {
            OwnedWorldRegionConnectionSpec::new(
                "starter_clearing",
                stable_contract_id("landmark_region", region.name.as_ref()),
                "landmark_route",
            )
            .with_tags(owned_tags(["generated", family.family_id.as_ref()]))
        })
    }));
    connections.extend(macro_layout.watercourse.regions.iter().map(|region| {
        OwnedWorldRegionConnectionSpec::new(
            "starter_clearing",
            stable_contract_id("watercourse", region.name.as_ref()),
            "water_access",
        )
        .with_tags(owned_tags(["generated"]))
    }));

    let mut points_of_interest = Vec::new();
    points_of_interest.extend(macro_layout.topology_anchors.iter().map(|anchor| {
        OwnedWorldPointOfInterestSpec::new(
            anchor.id.clone(),
            anchor.name.as_ref(),
            anchor.kind.to_string(),
            anchor.position,
        )
        .with_tags(owned_tags(
            anchor
                .tags
                .iter()
                .map(|tag| tag.as_ref())
                .chain(["topology", "generated"]),
        ))
    }));
    points_of_interest.extend(macro_layout.mineral_landmarks.iter().flat_map(|family| {
        family.anchors.iter().map(|anchor| {
            OwnedWorldPointOfInterestSpec::new(
                stable_contract_id("landmark_anchor", anchor.name.as_ref()),
                anchor.name.as_ref(),
                "landmark_anchor",
                anchor.position,
            )
            .with_tags(owned_tags(["landmark", family.family_id.as_ref()]))
        })
    }));
    points_of_interest.extend(resource_front_points_of_interest(macro_layout));
    points_of_interest.push(
        OwnedWorldPointOfInterestSpec::new(
            "player_settlement_anchor",
            "Player Settlement Anchor",
            "settlement_anchor",
            siting.settlement_position,
        )
        .with_tags(owned_tags(["player_controlled", "selected_start"])),
    );

    let settlement_binding_by_candidate = settlement_bindings
        .iter()
        .map(|binding| (binding.candidate_id.as_ref(), binding))
        .collect::<BTreeMap<_, _>>();
    let mut settlement_candidates = siting
        .settlement_candidates
        .iter()
        .map(|candidate| {
            let binding = settlement_binding_by_candidate
                .get(candidate.id.as_ref())
                .copied();
            let mut spec = OwnedSettlementCandidateSpec::new(
                candidate.id.clone(),
                candidate.name.clone(),
                candidate.region_id.clone(),
                candidate.position,
                candidate.area,
                binding.map_or_else(
                    || {
                        if candidate.selected_start {
                            ScenarioSettlementControlKind::PlayerControlled
                        } else {
                            ScenarioSettlementControlKind::AiControlled
                        }
                    },
                    |binding| binding.control,
                ),
            )
            .with_bootstrap_policy(binding.map_or_else(
                || {
                    settlement_bootstrap_policy(
                        candidate,
                        player_start_policy,
                        start_policy_registry,
                    )
                },
                |binding| binding.bootstrap_policy.clone(),
            ))
            .with_tags(owned_tags(candidate.tags.iter().map(|tag| tag.as_ref())));
            if let Some(binding) = binding {
                spec = spec.with_settlement_id(binding.settlement_id);
            }
            if candidate.selected_start {
                spec = spec.selected_start();
            }
            spec
        })
        .collect::<Vec<_>>();
    if !settlement_candidates
        .iter()
        .any(|candidate| candidate.selected_start)
    {
        settlement_candidates.push(
            OwnedSettlementCandidateSpec::new(
                "player_settlement_selected_start",
                "Player Settlement Selected Start",
                "starter_clearing",
                siting.settlement_position,
                macro_layout.starter_clearing,
                ScenarioSettlementControlKind::PlayerControlled,
            )
            .with_bootstrap_policy(settlement_bootstrap_policy_fallback(player_start_policy))
            .selected_start()
            .with_tags(owned_tags(["generated", "selected_start"])),
        );
    }

    let mut world_tags = ecology_tags.to_vec();
    world_tags.push("generated_world_contract_v1".into());
    world_tags.push("region_graph_skeleton_v1".into());
    world_tags.push("region_corridor_network_v1".into());
    world_tags.push("region_boundary_barriers_v1".into());
    if siting
        .settlement_candidates
        .iter()
        .any(|candidate| !candidate.selected_start)
    {
        world_tags.push("settlement_bootstrap_policies_v1".into());
    }
    if macro_layout
        .resource_band(GeneratedResourceBandKind::FrontierFallenTimber)
        .is_some()
        || macro_layout
            .resource_band(GeneratedResourceBandKind::FrontierBerries)
            .is_some()
        || macro_layout
            .resource_band(GeneratedResourceBandKind::FrontierFishing)
            .is_some()
    {
        world_tags.push("expansion_resource_fronts_v1".into());
        world_tags.push("neutral_landmarks_v1".into());
    }
    world_tags.push(region_graph_skeleton.policy_id.clone());
    world_tags.push("bounded_start_compatible".into());
    let mut sorted_world_tags = world_tags
        .iter()
        .map(|tag| tag.to_string())
        .collect::<Vec<_>>();
    sort_authored_tags(&mut sorted_world_tags);

    GeneratedWorldContractSpecs {
        regions,
        connections,
        points_of_interest,
        settlement_candidates,
        world_tags: sorted_world_tags
            .into_iter()
            .map(Box::<str>::from)
            .collect(),
    }
}

const STARTER_SATELLITE_POLICY_ID: &str = "sparse_camp_v1";
const FRONTIER_OUTPOST_POLICY_ID: &str = "blank_start_v1";

fn settlement_bootstrap_policy(
    candidate: &siting::GeneratedSettlementCandidate,
    player_start_policy: &ProceduralStartPolicy,
    start_policy_registry: &ProceduralStartPolicyRegistry,
) -> OwnedSettlementBootstrapPolicySpec {
    let (policy, bootstrap_policy) = settlement_bootstrap_policy_definition(
        candidate,
        player_start_policy,
        start_policy_registry,
    );
    let _ = policy;
    bootstrap_policy
}

fn settlement_bootstrap_policy_fallback(
    player_start_policy: &ProceduralStartPolicy,
) -> OwnedSettlementBootstrapPolicySpec {
    settlement_bootstrap_policy_with_tags(
        player_start_policy,
        SettlementBootstrapRole::PrimarySettlement,
        owned_tags([
            "bootstrap_policy",
            "generated",
            "opening_safe",
            "primary_settlement",
        ]),
    )
}

fn settlement_bootstrap_policy_with_tags(
    policy: &ProceduralStartPolicy,
    role: SettlementBootstrapRole,
    bootstrap_tags: Arc<[Box<str>]>,
) -> OwnedSettlementBootstrapPolicySpec {
    OwnedSettlementBootstrapPolicySpec {
        policy_id: policy.id().into(),
        policy_label: policy.label().into(),
        role,
        population_band: policy.population_band(),
        starter_template_id: policy.starter_template_id().map(Into::into),
        household_count: policy.household_count(),
        citizen_count: policy.citizen_count(),
        starter_structure_kinds: policy
            .starter_structure_kinds()
            .map(Box::<str>::from)
            .collect(),
        starter_site_targets: policy
            .starter_site_targets()
            .map(Box::<str>::from)
            .collect(),
        stock_posture: policy.stock_posture(),
        bootstrap_tags,
    }
}

fn settlement_bootstrap_policy_definition<'a>(
    candidate: &siting::GeneratedSettlementCandidate,
    player_start_policy: &'a ProceduralStartPolicy,
    start_policy_registry: &'a ProceduralStartPolicyRegistry,
) -> (
    &'a ProceduralStartPolicy,
    OwnedSettlementBootstrapPolicySpec,
) {
    let (policy, role, bootstrap_tags) = settlement_bootstrap_policy_resolution(
        candidate,
        player_start_policy,
        start_policy_registry,
    );
    (
        policy,
        settlement_bootstrap_policy_with_tags(policy, role, bootstrap_tags),
    )
}

fn settlement_bootstrap_policy_resolution<'a>(
    candidate: &siting::GeneratedSettlementCandidate,
    player_start_policy: &'a ProceduralStartPolicy,
    start_policy_registry: &'a ProceduralStartPolicyRegistry,
) -> (
    &'a ProceduralStartPolicy,
    SettlementBootstrapRole,
    Arc<[Box<str>]>,
) {
    if candidate.selected_start {
        return (
            player_start_policy,
            SettlementBootstrapRole::PrimarySettlement,
            owned_tags([
                "bootstrap_policy",
                "generated",
                "opening_safe",
                "primary_settlement",
            ]),
        );
    }

    if candidate
        .tags
        .iter()
        .any(|tag| tag.as_ref() == "starter_plateau")
    {
        return (
            start_policy_registry
                .policy(STARTER_SATELLITE_POLICY_ID)
                .unwrap_or_else(|| {
                    panic!(
                        "missing generated settlement bootstrap policy `{STARTER_SATELLITE_POLICY_ID}`"
                    )
                }),
            SettlementBootstrapRole::SatelliteSettlement,
            owned_tags([
                "bootstrap_policy",
                "generated",
                "shared_sparse_camp",
                "starter_support",
            ]),
        );
    }

    (
        start_policy_registry
            .policy(FRONTIER_OUTPOST_POLICY_ID)
            .unwrap_or_else(|| {
                panic!(
                    "missing generated settlement bootstrap policy `{FRONTIER_OUTPOST_POLICY_ID}`"
                )
            }),
        SettlementBootstrapRole::FrontierOutpost,
        owned_tags([
            "bootstrap_policy",
            "expansion_frontier",
            "generated",
            "long_haul_outpost",
        ]),
    )
}

fn owned_tags<'a>(tags: impl IntoIterator<Item = &'a str>) -> Arc<[Box<str>]> {
    let mut tags = tags.into_iter().map(str::to_string).collect::<Vec<_>>();
    sort_authored_tags(&mut tags);
    tags.into_iter()
        .map(Box::<str>::from)
        .collect::<Vec<_>>()
        .into()
}

fn owned_graph_tags<'a>(tags: impl IntoIterator<Item = &'a str>) -> Arc<[Box<str>]> {
    let mut tags = tags.into_iter().map(str::to_string).collect::<Vec<_>>();
    sort_authored_tags(&mut tags);
    tags.dedup();
    tags.into_iter()
        .map(Box::<str>::from)
        .collect::<Vec<_>>()
        .into()
}

fn spawn_region_contract_id(region: &super::layout::GeneratedSpawnRegionLayout) -> String {
    region.slot().map_or_else(
        || stable_contract_id("spawn_region", region.name.as_ref()),
        |slot| format!("spawn_region_slot_{}", slot.0),
    )
}

fn settlement_slot_tag(slot: crate::gameplay::world::SettlementSpawnSlot) -> &'static str {
    match slot.0 {
        0 => "settlement_slot_0",
        1 => "settlement_slot_1",
        2 => "settlement_slot_2",
        _ => "settlement_slot_other",
    }
}

fn resource_front_points_of_interest(
    macro_layout: &GeneratedMacroLayout,
) -> impl Iterator<Item = OwnedWorldPointOfInterestSpec> + '_ {
    [
        GeneratedResourceBandKind::FrontierFallenTimber,
        GeneratedResourceBandKind::FrontierBerries,
        GeneratedResourceBandKind::FrontierFishing,
        GeneratedResourceBandKind::FarStoneRidge,
    ]
    .into_iter()
    .flat_map(|kind| {
        macro_layout
            .resource_band(kind)
            .into_iter()
            .flat_map(move |band| {
                band.positions
                    .iter()
                    .copied()
                    .enumerate()
                    .map(move |(index, position)| {
                        let (name, emphasis) = resource_front_landmark_metadata(kind, index);
                        OwnedWorldPointOfInterestSpec::new(
                            stable_contract_id("resource_front", name.as_ref()),
                            name,
                            "neutral_landmark",
                            position,
                        )
                        .with_tags(owned_tags([
                            "neutral_landmark",
                            "resource_front",
                            emphasis,
                            resource_front_kind_tag(kind),
                        ]))
                    })
            })
    })
}

fn resource_front_landmark_metadata(
    kind: GeneratedResourceBandKind,
    index: usize,
) -> (String, &'static str) {
    let ordinal = index + 1;
    match kind {
        GeneratedResourceBandKind::FrontierFallenTimber => {
            (format!("Timber Verge {ordinal}"), "outer_world_attraction")
        }
        GeneratedResourceBandKind::FrontierBerries => (
            format!("Foraging Verge {ordinal}"),
            "outer_world_attraction",
        ),
        GeneratedResourceBandKind::FrontierFishing => {
            (format!("Fishing Reach {ordinal}"), "outer_world_attraction")
        }
        GeneratedResourceBandKind::FarStoneRidge => (
            format!("Stone Pressure Front {ordinal}"),
            "outer_world_pressure",
        ),
        _ => unreachable!(),
    }
}

fn resource_front_kind_tag(kind: GeneratedResourceBandKind) -> &'static str {
    match kind {
        GeneratedResourceBandKind::FrontierFallenTimber => "frontier_timber",
        GeneratedResourceBandKind::FrontierBerries => "frontier_forage",
        GeneratedResourceBandKind::FrontierFishing => "frontier_fishing",
        GeneratedResourceBandKind::FarStoneRidge => "stone_pressure_front",
        _ => unreachable!(),
    }
}

fn stable_contract_id(prefix: &str, label: &str) -> String {
    let mut id = String::with_capacity(prefix.len() + label.len() + 1);
    id.push_str(prefix);
    id.push('_');
    for byte in label.bytes() {
        if byte.is_ascii_alphanumeric() {
            id.push(byte.to_ascii_lowercase() as char);
        } else if !id.ends_with('_') {
            id.push('_');
        }
    }
    id.trim_end_matches('_').to_string()
}

fn ecology_pacing_detail(
    bundle: &ProceduralEcologyPacingBundle,
    wildlife_registry: &WildlifeSpeciesRegistry,
) -> ProceduralEcologyPacingDetail {
    ProceduralEcologyPacingDetail {
        bundle_id: bundle.bundle_id.clone(),
        source_id: bundle.source_id.clone(),
        source_label: bundle.source_label.clone(),
        ecology_band_ids: bundle.ecology_band_ids.clone(),
        ecology_band_labels: bundle.ecology_band_labels.clone(),
        pacing_knob_ids: bundle.pacing_knob_ids.clone(),
        pacing_knob_labels: bundle.pacing_knob_labels.clone(),
        biome: bundle.metadata.biome.clone(),
        climate: bundle.metadata.climate.clone(),
        tags: bundle.metadata.tags.clone(),
        resource_bands: bundle
            .resource_bands
            .iter()
            .map(|band| ProceduralResourceBandPacingDetail {
                kind: band.kind.to_string().into_boxed_str(),
                family_id: band.family_id.clone(),
                node_id: band.node_id().into(),
                amount_per_node: band.amount_per_node,
                minimum_accessible_nodes: u32::try_from(band.minimum_accessible_nodes())
                    .unwrap_or(u32::MAX),
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
        wildlife_families: bundle
            .wildlife
            .habitat_families()
            .map(|family| ProceduralWildlifeFamilyPacingDetail {
                family_id: family.family_id.clone(),
                lane_rule: format!("{:?}", family.lane_rule).into_boxed_str(),
                min_distance_from_clearing: family.min_distance_from_clearing,
                min_spawn_separation: family.min_spawn_separation,
                species_mixes: family
                    .species_mixes
                    .iter()
                    .map(|mix| ProceduralWildlifeMixPacingDetail {
                        mix_id: mix.mix_id.clone(),
                        weight: mix.weight,
                        species: mix
                            .groups
                            .iter()
                            .map(|group| ProceduralWildlifeSpeciesPacingDetail {
                                label: wildlife_registry.label(group.species).into(),
                                density_per_100_cells: format!(
                                    "{:.2}",
                                    group.density_per_100_cells
                                )
                                .into_boxed_str(),
                                speed: format!("{:.2}", group.speed).into_boxed_str(),
                                roam_start_index: group.roam_start_index,
                            })
                            .collect::<Vec<_>>()
                            .into_boxed_slice(),
                    })
                    .collect::<Vec<_>>()
                    .into_boxed_slice(),
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
        guardrails: ProceduralOpeningViabilityGuardrailDetail {
            nearby_food_nodes: bundle.guardrails.nearby_food_nodes,
            nearby_food_amount: bundle.guardrails.nearby_food_amount,
            nearby_wood_amount: bundle.guardrails.nearby_wood_amount,
            material_expedition_nodes: bundle.guardrails.material_expedition_nodes,
            wildlife_min_distance_from_clearing: bundle
                .guardrails
                .wildlife_min_distance_from_clearing,
        },
    }
}

fn procedural_preset_path(preset_id: &str) -> String {
    format!("procedural start preset `{preset_id}`")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::economy::test_support;
    use crate::gameplay::world::bootstrap::layout::GeneratedResourceBandKind;
    use crate::gameplay::world::bootstrap::preset_ids;
    use crate::gameplay::world::{
        GridPosition, GridRect, NavigationGrid, ResourceNodeBlockerOptions,
        ResourceNodeHarvestAccessState, SettlementSpawnSlot, TerrainRegistry, WildlifeSpeciesId,
        WildlifeSpeciesRegistry, resource_node_blocker,
    };

    fn player_spawn_region(manifest: &LoadedScenarioManifest) -> GridRect {
        manifest
            .spawn_regions
            .iter()
            .find(|region| region.slot == Some(SettlementSpawnSlot(0)))
            .expect("generated manifest should expose a player settlement spawn region")
            .area
    }

    fn assert_seeded_settlement_fits_region(
        settlement: &crate::gameplay::world::bootstrap::loaded::LoadedScenarioSettlement,
        region: GridRect,
    ) {
        assert!(
            region.contains(settlement.position),
            "settlement anchor {:?} should stay inside {:?}",
            settlement.position,
            region
        );
        for building in settlement.buildings.iter() {
            assert!(
                region.contains(building.position),
                "building {:?} should stay inside {:?}",
                building.position,
                region
            );
        }
        for site in settlement.sites.iter() {
            assert!(
                region.contains(site.position),
                "construction site {:?} should stay inside {:?}",
                site.position,
                region
            );
        }
        for anchor in settlement.storage_anchors.iter() {
            assert!(
                region.contains(anchor.position),
                "storage anchor {:?} should stay inside {:?}",
                anchor.position,
                region
            );
        }
        for household in settlement.households.iter() {
            for citizen in household.citizens.iter() {
                assert!(
                    region.contains(citizen.position),
                    "citizen {} at {:?} should stay inside {:?}",
                    citizen.name,
                    citizen.position,
                    region
                );
            }
        }
    }

    fn starter_stash_contents(
        settlement: &crate::gameplay::world::bootstrap::loaded::LoadedScenarioSettlement,
    ) -> Vec<(crate::gameplay::economy::ResourceId, u32)> {
        settlement.storage_anchors[0]
            .contents
            .iter()
            .map(|entry| (entry.resource, entry.amount))
            .collect()
    }

    fn resource_positions(manifest: &LoadedScenarioManifest, node_id: &str) -> Vec<GridPosition> {
        let node_kind = test_support::test_node_kind(node_id);
        manifest
            .resource_nodes
            .iter()
            .filter_map(|node| (node.kind == node_kind).then_some(node.position))
            .collect()
    }

    fn navigation_from_manifest(manifest: &LoadedScenarioManifest) -> NavigationGrid {
        let terrain_registry = TerrainRegistry::shared();
        let catalogs = load_gameplay_catalogs_from_assets().expect("catalogs should load");

        super::super::navigation_grid::build_bootstrap_navigation_grid(
            manifest,
            &catalogs.construction_catalog,
            terrain_registry,
        )
    }

    #[test]
    fn bounded_v1_preset_resolves_through_owned_bootstrap_path() {
        let preset = ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let manifest =
            resolve_generated_preset_manifest(preset_ids::BOUNDED_V1).expect("preset should load");

        assert_eq!(manifest.map_name.as_ref(), "Generated Bounded Start");
        let generation_provenance = manifest
            .generation_provenance()
            .expect("generated manifests should retain provenance");
        assert_eq!(
            generation_provenance.request.world_selection_id(),
            preset_ids::BOUNDED_V1
        );
        assert_eq!(
            generation_provenance.request.start_policy_id(),
            "seeded_camp_v1"
        );
        assert!(
            generation_provenance
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.stage == ProceduralGenerationStage::Siting)
        );
        assert!(
            generation_provenance
                .diagnostics
                .iter()
                .any(
                    |diagnostic| diagnostic.stage == ProceduralGenerationStage::Resources
                        && diagnostic.message.as_ref().contains("follow_up")
                )
        );
        assert!(generation_provenance.diagnostics.iter().any(|diagnostic| {
            diagnostic.stage == ProceduralGenerationStage::Resources
                && diagnostic
                    .message
                    .as_ref()
                    .contains("frontier_forage_front")
        }));
        assert!(generation_provenance.diagnostics.iter().any(|diagnostic| {
            diagnostic.stage == ProceduralGenerationStage::Resources
                && diagnostic
                    .message
                    .as_ref()
                    .contains("frontier_barley_front")
        }));
        assert_eq!(
            generation_provenance.request.retry_policy_max_attempts, 3,
            "the bounded preset retry policy should reach provenance consumers"
        );
        assert!(
            generation_provenance.attempt_index
                < generation_provenance.request.retry_policy_max_attempts,
            "generated manifests should retain a successful retry attempt index"
        );
        let topology_seed = generation_provenance
            .stream_seed(ProceduralGenerationStage::Topology)
            .expect("generated manifests should retain the topology stream seed");
        let macro_layout =
            super::topology::run_topology_stage(super::topology::TopologyStageInput {
                preset,
                requested_seed: generation_provenance.request.requested_seed(),
                attempt_index: generation_provenance.attempt_index,
                stage_seed: topology_seed,
                terrain_registry: TerrainRegistry::shared(),
            })
            .macro_layout;
        assert_eq!(
            generation_provenance
                .streams
                .iter()
                .map(|stream| stream.stage.to_string())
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
        let topology_detail = generation_provenance
            .resolved_details
            .topology
            .as_ref()
            .expect("generated manifests should retain topology detail");
        assert_eq!(
            topology_detail.landscape_archetype_id.as_ref(),
            "rich_bounded_v1"
        );
        assert_eq!(
            topology_detail.watercourse_family_id.as_ref(),
            "bounded_watercourses_v1"
        );
        assert!(
            topology_detail
                .anchors
                .iter()
                .any(|anchor| anchor.role.as_ref() == "starter_siting_candidate")
        );
        assert!(
            topology_detail
                .anchors
                .iter()
                .any(|anchor| anchor.role.as_ref() == "shoreline_focus")
        );
        assert!(
            topology_detail
                .regions
                .iter()
                .any(|region| region.role.as_ref() == "first_wave_build_plateau")
        );
        assert!(topology_detail.region_corridors.iter().any(|corridor| {
            corridor.kind.as_ref() == "opening_access"
                && corridor.from_region_id.as_ref() == "opening_basin"
        }));
        assert!(
            topology_detail
                .landmark_families
                .iter()
                .any(|family| family.name.as_ref().contains("Stone"))
        );
        assert_eq!(
            topology_detail.region_graph.policy_id.as_ref(),
            "bounded-river-region-graph-v1"
        );
        assert!(topology_detail.region_graph.regions.iter().any(|region| {
            region.id.as_ref() == "opening_basin"
                && region.role.as_ref() == "starter_basin"
                && region.scale_band.as_ref() == "opening"
        }));
        assert!(
            topology_detail
                .region_graph
                .connections
                .iter()
                .any(|connection| {
                    connection.from_region_id.as_ref() == "opening_basin"
                        && connection.to_region_id.as_ref() == "outer_resource_front"
                        && connection.intent.as_ref() == "opening_access"
                })
        );
        let siting_detail = generation_provenance
            .resolved_details
            .siting
            .as_ref()
            .expect("generated manifests should retain siting detail");
        assert!(!siting_detail.site_candidate.is_empty());
        let wildlife_detail = generation_provenance
            .resolved_details
            .wildlife
            .as_ref()
            .expect("generated manifests should retain wildlife detail");
        let ecology_detail = generation_provenance
            .resolved_details
            .ecology_pacing
            .as_ref()
            .expect("generated manifests should retain ecology-pacing detail");
        assert_eq!(
            ecology_detail
                .pacing_knob_ids
                .iter()
                .map(|id| id.as_ref())
                .collect::<Vec<_>>(),
            vec!["balanced_seeded_camp_opening_v1"]
        );
        assert_eq!(ecology_detail.guardrails.nearby_food_nodes, 4);
        assert!(ecology_detail.guardrails.nearby_wood_amount >= 60);
        assert_eq!(wildlife_detail.habitats.len(), 5);
        assert!(
            generation_provenance
                .summary()
                .contains("ecology_pacing[bundle=")
        );
        let world_contract_detail = generation_provenance
            .resolved_details
            .world_contract
            .as_ref()
            .expect("generated manifests should retain world contract provenance");
        assert!(!world_contract_detail.regions.is_empty());
        assert!(!world_contract_detail.region_connections.is_empty());
        assert!(world_contract_detail.regions.iter().any(|region| {
            region.id.as_ref() == "opening_basin"
                && region.kind.as_ref() == "starter_basin"
                && region
                    .tags
                    .iter()
                    .any(|tag| tag.as_ref() == "region_graph_skeleton")
        }));
        assert!(world_contract_detail.regions.iter().any(|region| {
            region.kind.as_ref() == "region_corridor"
                && region
                    .tags
                    .iter()
                    .any(|tag| tag.as_ref() == "region_graph_corridor")
        }));
        assert!(
            world_contract_detail
                .region_connections
                .iter()
                .any(|connection| {
                    connection.from_region_id.as_ref() == "outer_resource_front"
                        && connection.to_region_id.as_ref() == "stone_ridge_front"
                        && connection.kind.as_ref() == "resource_route"
                })
        );
        assert!(
            world_contract_detail
                .points_of_interest
                .iter()
                .any(|point| {
                    point.kind.as_ref() == "settlement_anchor"
                        || point.kind.as_ref() == "region_corridor_chokepoint"
                        || point.kind.as_ref() == "neutral_landmark"
                })
        );
        assert!(
            world_contract_detail
                .settlement_candidates
                .iter()
                .any(|candidate| candidate.selected_start)
        );
        assert_eq!(world_contract_detail.settlement_candidates.len(), 3);
        assert!(
            world_contract_detail
                .settlement_candidates
                .iter()
                .any(|candidate| {
                    !candidate.selected_start
                        && candidate.control.as_ref() == "AiControlled"
                        && candidate.region_id.as_ref() == "outer_resource_front"
                        && candidate.bootstrap_policy.as_ref().is_some_and(|policy| {
                            policy.policy_id.as_ref() == "blank_start_v1"
                                && policy.role.as_ref() == "frontier_outpost"
                                && policy.stock_posture.as_ref() == "lean"
                        })
                })
        );
        assert!(
            world_contract_detail
                .settlement_candidates
                .iter()
                .any(|candidate| {
                    candidate.selected_start
                        && candidate.bootstrap_policy.as_ref().is_some_and(|policy| {
                            policy.policy_id.as_ref() == "seeded_camp_v1"
                                && policy.role.as_ref() == "primary_settlement"
                                && policy.stock_posture.as_ref() == "provisioned"
                        })
                })
        );
        assert!(
            generation_provenance
                .summary()
                .contains("world_contract[regions=")
        );
        assert_eq!(
            manifest.starting_season,
            crate::gameplay::world::Season::Autumn
        );
        let ecology_metadata = manifest
            .ecology_metadata()
            .expect("generated manifests should carry ecology metadata");
        assert_eq!(ecology_metadata.biome, "temperate_lowland");
        assert_eq!(ecology_metadata.climate, "single_climate_autumn");
        assert!(
            ecology_metadata
                .tags
                .iter()
                .any(|tag| tag == "rich_procgen")
        );
        let authored_contract = manifest.authored_contract();
        let authored_ecology = authored_contract
            .world
            .ecology_metadata
            .expect("generated authored contract should retain ecology metadata");
        assert_eq!(authored_ecology.biome, "temperate_lowland");
        assert_eq!(authored_ecology.climate, "single_climate_autumn");
        assert!(
            authored_contract
                .world
                .terrain_features
                .iter()
                .any(|feature| {
                    feature.resource_stand.as_ref().is_some_and(|stand| {
                        stand.recovery.as_ref().is_some_and(|recovery| {
                            !recovery.stand_family_id.is_empty()
                                && recovery.target_density_per_100_cells > 0
                        })
                    })
                })
        );
        assert!(!authored_contract.world.regions.is_empty());
        assert!(!authored_contract.world.region_connections.is_empty());
        assert!(
            authored_contract
                .world
                .points_of_interest
                .iter()
                .any(|point| point.kind == "settlement_anchor")
        );
        assert!(
            authored_contract
                .world
                .points_of_interest
                .iter()
                .any(|point| point.kind == "neutral_landmark")
        );
        assert!(
            authored_contract
                .world
                .settlement_candidates
                .iter()
                .any(|candidate| candidate.selected_start)
        );
        assert!(
            authored_contract
                .world
                .settlement_candidates
                .iter()
                .any(|candidate| {
                    !candidate.selected_start
                        && candidate.control
                            == super::super::spec::ScenarioSettlementControlKind::AiControlled
                        && candidate.bootstrap_policy.as_ref().is_some_and(|policy| {
                            policy.policy_id == "blank_start_v1"
                                && policy.role
                                    == super::super::spec::SettlementBootstrapRole::FrontierOutpost
                        })
                })
        );
        assert!(
            authored_contract
                .world
                .settlement_candidates
                .iter()
                .any(|candidate| {
                    candidate.selected_start
                        && candidate.bootstrap_policy.as_ref().is_some_and(|policy| {
                            policy.policy_id == "seeded_camp_v1"
                                && policy.role
                                    == super::super::spec::SettlementBootstrapRole::PrimarySettlement
                        })
                })
        );
        assert!(
            authored_contract
                .world
                .world_tags
                .iter()
                .any(|tag| tag == "generated_world_contract_v1")
        );
        assert!(
            authored_contract
                .world
                .world_tags
                .iter()
                .any(|tag| tag == "region_graph_skeleton_v1")
        );
        assert!(
            authored_contract
                .world
                .world_tags
                .iter()
                .any(|tag| tag == "region_corridor_network_v1")
        );
        assert!(
            authored_contract
                .world
                .world_tags
                .iter()
                .any(|tag| tag == "settlement_bootstrap_policies_v1")
        );
        assert!(
            authored_contract
                .world
                .world_tags
                .iter()
                .any(|tag| tag == "expansion_resource_fronts_v1")
        );
        assert!(
            authored_contract
                .world
                .world_tags
                .iter()
                .any(|tag| tag == "neutral_landmarks_v1")
        );
        assert_eq!(manifest.settlements.len(), 3);
        assert_eq!(
            manifest
                .settlements
                .iter()
                .filter(|settlement| {
                    settlement.control
                        == super::super::spec::ScenarioSettlementControlKind::AiControlled
                })
                .count(),
            2
        );
        assert!(
            manifest
                .settlements
                .iter()
                .filter(|settlement| {
                    settlement.control
                        == super::super::spec::ScenarioSettlementControlKind::AiControlled
                })
                .all(|settlement| {
                    settlement.bootstrap_policy.as_ref().is_some_and(|policy| {
                        policy.policy_id.as_ref() == "blank_start_v1"
                            || policy.policy_id.as_ref() == "sparse_camp_v1"
                    }) && settlement
                        .storage_anchors
                        .iter()
                        .all(|anchor| !anchor.starter_stash)
                })
        );
        assert!(manifest.spawn_regions.len() >= 8);
        assert!(
            manifest
                .spawn_regions
                .iter()
                .filter_map(|region| region.slot)
                .collect::<Vec<_>>()
                .contains(&SettlementSpawnSlot(0))
        );
        assert!(
            manifest
                .spawn_regions
                .iter()
                .filter_map(|region| region.slot)
                .collect::<Vec<_>>()
                .contains(&SettlementSpawnSlot(1))
        );
        assert!(
            manifest
                .spawn_regions
                .iter()
                .filter_map(|region| region.slot)
                .collect::<Vec<_>>()
                .contains(&SettlementSpawnSlot(2))
        );
        assert_eq!(
            manifest
                .settlement_by_control(
                    super::super::spec::ScenarioSettlementControlKind::PlayerControlled
                )
                .settlement_name
                .as_ref(),
            "Player Settlement"
        );
        let player_settlement = manifest.settlement_by_control(
            super::super::spec::ScenarioSettlementControlKind::PlayerControlled,
        );
        let player_spawn_region = player_spawn_region(&manifest);
        assert_eq!(
            manifest.starter_clearing_area, macro_layout.starter_clearing,
            "generated manifest should preserve the topology-stage starter clearing"
        );
        assert!(
            manifest
                .starter_clearing_area
                .contains_rect(player_spawn_region)
        );
        assert!(
            macro_layout
                .buildable_plateau_containing_rect(player_spawn_region)
                .is_some()
        );
        assert_seeded_settlement_fits_region(player_settlement, player_spawn_region);
        let settlement_area = player_settlement.occupied_area();
        assert!(
            macro_layout
                .buildable_plateau_containing_rect(settlement_area)
                .is_some()
        );
        assert!(
            StarterSettlementTemplateRegistry::shared()
                .template(preset.starter_template_id())
                .expect("bounded preset starter template should exist")
                .matching_variant_for_loaded_settlement(player_settlement)
                .is_some()
        );
        assert_eq!(player_settlement.households.len(), 1);
        assert_eq!(player_settlement.buildings.len(), 1);
        assert_eq!(player_settlement.buildings[0].kind.as_ref(), "hut");
        assert_eq!(player_settlement.sites.len(), 1);
        assert_eq!(player_settlement.sites[0].target.as_ref(), "campfire");
        assert_eq!(player_settlement.storage_anchors.len(), 1);
        assert!(player_settlement.storage_anchors[0].starter_stash);
        assert_eq!(
            player_settlement.storage_anchors[0]
                .contents
                .iter()
                .map(|entry| (entry.resource, entry.amount))
                .collect::<Vec<_>>(),
            vec![
                (test_support::test_id("dried_meat"), 4),
                (test_support::test_id("dried_fish"), 8),
                (test_support::test_id("sticks"), 12),
                (test_support::test_id("wood_logs"), 8)
            ]
        );
        assert_eq!(
            player_settlement
                .resource_targets
                .iter()
                .map(|target| (target.resource, target.amount))
                .collect::<Vec<_>>(),
            vec![(test_support::test_id("sticks"), 12)]
        );
        assert!(
            manifest
                .resource_nodes
                .iter()
                .any(|node| node.kind == test_support::test_node_kind("timber_tree"))
        );

        let camp_position = manifest
            .settlement_by_control(
                super::super::spec::ScenarioSettlementControlKind::PlayerControlled,
            )
            .position;
        let stick_positions = resource_positions(&manifest, "stick_scrub");
        let fallen_timber_positions = resource_positions(&manifest, "fallen_timber");
        let berry_positions = resource_positions(&manifest, "berry_bush");
        let barley_positions = resource_positions(&manifest, "wild_barley_patch");
        let fishing_positions = resource_positions(&manifest, "fishing_spot");
        let stone_positions = resource_positions(&manifest, "stone_outcrop_harvest");
        let terrain_registry = TerrainRegistry::shared();
        let water_regions = manifest
            .terrain_features
            .iter()
            .filter(|feature| terrain_registry.is_water(feature.kind))
            .map(|feature| feature.footprint)
            .collect::<Vec<_>>();

        assert_eq!(stick_positions.len(), 2);
        assert_eq!(fallen_timber_positions.len(), 3);
        assert_eq!(berry_positions.len(), 7);
        assert_eq!(barley_positions.len(), 7);
        assert_eq!(fishing_positions.len(), 7);
        assert_eq!(stone_positions.len(), 2);
        assert!(!water_regions.is_empty());

        assert!(
            stick_positions[0].manhattan_distance(camp_position)
                != stick_positions[1].manhattan_distance(camp_position)
        );
        assert!(
            fallen_timber_positions[0].manhattan_distance(camp_position)
                != fallen_timber_positions[1].manhattan_distance(camp_position)
        );
        assert!(
            berry_positions
                .iter()
                .map(|position| position.manhattan_distance(camp_position))
                .min()
                .unwrap_or_default()
                < berry_positions
                    .iter()
                    .map(|position| position.manhattan_distance(camp_position))
                    .max()
                    .unwrap_or_default()
        );
        assert!(
            barley_positions
                .iter()
                .map(|position| position.manhattan_distance(camp_position))
                .min()
                .unwrap_or_default()
                < barley_positions
                    .iter()
                    .map(|position| position.manhattan_distance(camp_position))
                    .max()
                    .unwrap_or_default()
        );
        assert!(
            fishing_positions
                .iter()
                .map(|position| position.manhattan_distance(camp_position))
                .min()
                .unwrap_or_default()
                < fishing_positions
                    .iter()
                    .map(|position| position.manhattan_distance(camp_position))
                    .max()
                    .unwrap_or_default()
        );
        assert!(fishing_positions.iter().all(|position| {
            water_regions
                .iter()
                .any(|water_region| water_region.contains(*position))
        }));
        assert!(
            macro_layout
                .stone_resource_positions()
                .all(|position| stone_positions.contains(&position))
        );
        assert!(
            stone_positions
                .iter()
                .map(|position| position.manhattan_distance(camp_position))
                .min()
                .unwrap_or_default()
                > stick_positions
                    .iter()
                    .chain(fallen_timber_positions.iter())
                    .chain(berry_positions.iter())
                    .map(|position| position.manhattan_distance(camp_position))
                    .min()
                    .unwrap_or_default()
        );

        let navigation = navigation_from_manifest(&manifest);
        for node in manifest.resource_nodes.iter() {
            for &facet in node.facet_templates.iter() {
                assert!(
                    resource_node_blocker(
                        &navigation,
                        ResourceNodeHarvestAccessState::new(
                            node.position,
                            facet.stock,
                            facet.access,
                            facet.renewal,
                            facet.seasonal_state,
                        ),
                        ResourceNodeBlockerOptions::new(),
                    )
                    .is_none(),
                    "generated node at {:?} should keep harvest access",
                    node.position
                );
            }
        }

        let wildlife = manifest.wildlife_spawns.iter().collect::<Vec<_>>();
        let habitat_regions = macro_layout.wildlife_habitat_regions().collect::<Vec<_>>();
        let wildlife_registry = WildlifeSpeciesRegistry::shared();
        assert!(!wildlife.is_empty());
        assert!(habitat_regions.len() >= 4);
        for spawn in wildlife.iter() {
            assert!(
                spawn.species == WildlifeSpeciesId::from_authored_key("deer")
                    || spawn.species == WildlifeSpeciesId::from_authored_key("wild_pig")
            );
            let habitat = habitat_regions
                .iter()
                .find(|habitat| habitat.area == spawn.habitat)
                .expect("wildlife spawn habitat should match a generated habitat region");
            let family = preset
                .resolved_ecology_pacing_bundle(
                    generation_provenance.request.requested_seed(),
                    generation_provenance.attempt_index,
                )
                .wildlife
                .habitat_family(habitat.wildlife_family_id().expect("habitat family id"))
                .expect("generated wildlife family should exist on the preset");
            let placement = macro_layout.wildlife_placement_for_habitat(habitat, family.lane_rule);
            let herd_key = spawn
                .herd_key
                .as_deref()
                .expect("generated wildlife spawn should carry a herd key");
            assert!(herd_key.starts_with("generated:"));
            assert!(herd_key.contains(habitat.wildlife_family_id().expect("habitat family id")));
            assert!(herd_key.contains(wildlife_registry.key(spawn.species)));
            assert_eq!(spawn.habitat, habitat.area);
            assert_eq!(spawn.water_access, placement.water_access);
            assert!(placement.spawn_lane.contains(spawn.position));
            assert!(!manifest.starter_clearing_area.contains(spawn.position));
        }
    }

    #[test]
    fn world_request_supports_seeded_sparse_and_blank_openings_through_one_path() {
        let preset = ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let start_policies = ProceduralStartPolicyRegistry::shared();
        let seeded = resolve_generated_world_manifest(&preset.world_request(42))
            .expect("seeded world request should resolve");
        let sparse = resolve_generated_world_manifest(
            &preset.world_request_with_start_policy(
                42,
                start_policies
                    .policy("sparse_camp_v1")
                    .expect("sparse policy should exist"),
            ),
        )
        .expect("sparse world request should resolve");
        let blank = resolve_generated_world_manifest(
            &preset.world_request_with_start_policy(
                42,
                start_policies
                    .policy("blank_start_v1")
                    .expect("blank policy should exist"),
            ),
        )
        .expect("blank world request should resolve");

        for (manifest, start_policy_id) in [
            (&seeded, "seeded_camp_v1"),
            (&sparse, "sparse_camp_v1"),
            (&blank, "blank_start_v1"),
        ] {
            let provenance = manifest
                .generation_provenance()
                .expect("generated manifest should retain provenance");
            assert_eq!(
                provenance.request.world_selection_id(),
                preset_ids::BOUNDED_V1
            );
            assert_eq!(provenance.request.start_policy_id(), start_policy_id);
            assert!(manifest.settlements.len() >= 1);
            assert!(manifest.spawn_regions.len() >= 5);
            assert_seeded_settlement_fits_region(
                manifest.settlement_by_control(ScenarioSettlementControlKind::PlayerControlled),
                player_spawn_region(manifest),
            );
        }

        let seeded_provenance = seeded
            .generation_provenance()
            .expect("seeded manifest should retain provenance");
        let sparse_provenance = sparse
            .generation_provenance()
            .expect("sparse manifest should retain provenance");
        let blank_provenance = blank
            .generation_provenance()
            .expect("blank manifest should retain provenance");
        assert_eq!(
            seeded_provenance.resolved_world_identity.world_id,
            sparse_provenance.resolved_world_identity.world_id
        );
        assert_eq!(
            seeded_provenance.resolved_world_identity.world_id,
            blank_provenance.resolved_world_identity.world_id
        );

        let seeded_settlement =
            seeded.settlement_by_control(ScenarioSettlementControlKind::PlayerControlled);
        let sparse_settlement =
            sparse.settlement_by_control(ScenarioSettlementControlKind::PlayerControlled);
        let blank_settlement =
            blank.settlement_by_control(ScenarioSettlementControlKind::PlayerControlled);

        assert_eq!(seeded_settlement.households.len(), 1);
        assert_eq!(
            seeded_settlement.households[0].citizens.len(),
            sparse_settlement.households[0].citizens.len()
        );
        assert_eq!(
            sparse_settlement.households[0].citizens.len(),
            blank_settlement.households[0].citizens.len()
        );

        assert_eq!(seeded_settlement.buildings.len(), 1);
        assert_eq!(seeded_settlement.sites.len(), 1);
        assert_eq!(sparse_settlement.buildings.len(), 0);
        assert_eq!(sparse_settlement.sites.len(), 1);
        assert_eq!(blank_settlement.buildings.len(), 0);
        assert_eq!(blank_settlement.sites.len(), 0);

        assert!(
            StarterSettlementTemplateRegistry::shared()
                .template("sparse_camp_v1")
                .expect("sparse template should exist")
                .matching_variant_for_loaded_settlement(sparse_settlement)
                .is_some()
        );
        assert!(
            StarterSettlementTemplateRegistry::shared()
                .template("blank_start_v1")
                .expect("blank template should exist")
                .matching_variant_for_loaded_settlement(blank_settlement)
                .is_some()
        );

        assert_eq!(
            starter_stash_contents(seeded_settlement),
            vec![
                (test_support::test_id("dried_meat"), 4),
                (test_support::test_id("dried_fish"), 8),
                (test_support::test_id("sticks"), 12),
                (test_support::test_id("wood_logs"), 8),
            ]
        );
        assert_eq!(
            starter_stash_contents(sparse_settlement),
            vec![
                (test_support::test_id("dried_meat"), 4),
                (test_support::test_id("dried_fish"), 6),
                (test_support::test_id("sticks"), 10),
                (test_support::test_id("wood_logs"), 6),
            ]
        );
        assert_eq!(
            starter_stash_contents(blank_settlement),
            vec![
                (test_support::test_id("dried_meat"), 6),
                (test_support::test_id("dried_fish"), 6),
                (test_support::test_id("sticks"), 8),
                (test_support::test_id("wood_logs"), 4),
            ]
        );
    }

    #[test]
    fn generated_manifest_retry_policy_reports_terminal_validation_failure() {
        let catalogs = load_gameplay_catalogs_from_assets().expect("catalogs should load");
        let terrain_registry = TerrainRegistry::shared();
        let wildlife_registry = WildlifeSpeciesRegistry::shared();
        let spawn_region_registry = SpawnRegionRegistry::shared();
        let starter_templates = StarterSettlementTemplateRegistry::shared();
        let context = GeneratedPresetResolutionContext {
            construction_catalog: &catalogs.construction_catalog,
            node_catalog: &catalogs.node_catalog,
            resource_catalog: &catalogs.resource_catalog,
            start_policy_registry: ProceduralStartPolicyRegistry::shared(),
            starter_template_registry: starter_templates,
            terrain_registry,
            wildlife_registry,
            spawn_region_registry,
        };
        let mut preset = ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist")
            .clone();
        let landscape_profile = preset
            .landscape_profiles_mut()
            .first_mut()
            .expect("bounded preset should keep one landscape profile");
        landscape_profile.ecology_pacing_bundle.resource_bands = landscape_profile
            .ecology_pacing_bundle
            .resource_bands
            .iter()
            .filter(|band| band.kind != GeneratedResourceBandKind::FarStoneRidge)
            .cloned()
            .collect::<Vec<_>>()
            .into();

        let world_request = preset.world_request(17);
        let error = match resolve_generated_manifest_from_request(
            &preset,
            preset.start_policy(),
            &world_request,
            17,
            &context,
        ) {
            Ok(_) => panic!("missing far stone should exhaust the bounded retry policy"),
            Err(error) => error,
        };

        assert!(matches!(
            error,
            ScenarioLoadError::GeneratedStartValidationFailed {
                preset_id,
                seed,
                attempts,
                last_seed,
                last_attempt_provenance,
                ..
            } if preset_id.as_ref() == preset_ids::BOUNDED_V1
                && seed == 17
                && attempts == 3
                && last_seed == 19
                && last_attempt_provenance.attempt_index == 2
                && last_attempt_provenance.attempt_seed == 19
        ));
    }

    #[test]
    fn retrying_forager_shore_attempt_keeps_loaded_resource_positions_unique() {
        let catalogs = load_gameplay_catalogs_from_assets().expect("catalogs should load");
        let context = GeneratedPresetResolutionContext {
            construction_catalog: &catalogs.construction_catalog,
            node_catalog: &catalogs.node_catalog,
            resource_catalog: &catalogs.resource_catalog,
            start_policy_registry: ProceduralStartPolicyRegistry::shared(),
            starter_template_registry: StarterSettlementTemplateRegistry::shared(),
            terrain_registry: TerrainRegistry::shared(),
            wildlife_registry: WildlifeSpeciesRegistry::shared(),
            spawn_region_registry: SpawnRegionRegistry::shared(),
        };
        let preset = ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::FORAGER_SHORE_V1)
            .expect("forager shore preset should exist");
        let provenance = preset
            .generation_provenance(42, 2)
            .expect("retrying forager shore attempt should derive provenance");
        let generated =
            generate_preset_definition(preset, preset.start_policy(), provenance.clone(), &context)
                .expect("generation should succeed");
        let manifest = resolve_loaded_owned_scenario_manifest(
            preset.id(),
            &procedural_preset_path(preset.id()),
            generated.definition,
            context.resource_catalog,
            context.node_catalog,
        )
        .expect("generated definition should load before validation");
        let mut positions = manifest
            .resource_nodes
            .iter()
            .map(|node| (node.kind, node.position))
            .collect::<Vec<_>>();
        positions.sort_unstable_by_key(|(_, position)| (position.0.y, position.0.x));
        let duplicates = positions
            .windows(2)
            .filter(|pair| pair[0].1 == pair[1].1)
            .map(|pair| {
                format!(
                    "{:?}@{:?} conflicts with {:?}",
                    pair[0].0, pair[0].1, pair[1].0
                )
            })
            .collect::<Vec<_>>();

        assert!(
            duplicates.is_empty(),
            "loaded resource conflicts: {duplicates:?}"
        );
    }
}
