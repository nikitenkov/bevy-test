use std::cmp::Reverse;

use super::super::assets::ScenarioLoadError;
use super::super::layout::{
    FOREST_EDGE_WILDLIFE_HABITAT_FAMILY_ID, GeneratedMacroLayout, GeneratedResourceBandKind,
    RectInsets,
};
use super::super::owned::OwnedSpawnRegionSpec;
use super::super::presets::ProceduralStartPreset;
use super::super::provenance::{
    ProceduralSitingDetail, ProvenanceGridPosition, ProvenanceGridRect,
};
use super::super::start_policies::{ProceduralStartPlacementIntent, ProceduralStartPolicy};
use super::super::starter_templates::{
    StarterSettlementPlacementProfile, StarterSettlementPlacementVariant,
};
use crate::gameplay::world::{GridPosition, GridRect, SettlementSpawnSlot, SpawnRegionRegistry};
use crate::prelude::*;

const MIN_PREFERRED_BUILDABILITY_SURPLUS: u32 = 24;
const MAX_PREFERRED_CONNECTIVITY_DISTANCE: u32 = 16;
const MAX_PREFERRED_NEARBY_RESOURCE_DISTANCE: u32 = 60;
const MAX_PREFERRED_WATER_ACCESS_DISTANCE: u32 = 18;
const MIN_PREFERRED_WILDLIFE_SEPARATION: u32 = 4;
const MIN_PREFERRED_ENVELOPE_FIT_MARGIN: u32 = 1;
const STARTER_SITE_SELECTION_BONUS: i64 = 96;
const EXPANSION_SITE_SELECTION_BONUS: i64 = 24;

#[derive(Clone, Copy)]
pub struct SitingStageInput<'a> {
    pub preset: &'a ProceduralStartPreset,
    pub start_policy: &'a ProceduralStartPolicy,
    pub requested_seed: u64,
    pub attempt_index: u16,
    pub macro_layout: &'a GeneratedMacroLayout,
    pub stage_seed: u64,
    pub spawn_region_registry: &'a SpawnRegionRegistry,
    pub scenario_path: &'a str,
}

#[derive(Debug, Clone)]
pub struct SitingStageOutput {
    pub spawn_regions: Vec<OwnedSpawnRegionSpec>,
    pub settlement_position: GridPosition,
    pub placement_variant: StarterSettlementPlacementVariant,
    pub settlement_candidates: Vec<GeneratedSettlementCandidate>,
    pub diagnostics: Vec<Box<str>>,
    pub detail: ProceduralSitingDetail,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedSettlementCandidate {
    pub id: Box<str>,
    pub name: Box<str>,
    pub region_id: Box<str>,
    pub position: GridPosition,
    pub area: GridRect,
    pub selected_start: bool,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettlementSiteSourceKind {
    StarterPlateau,
    FrontierBand,
}

#[derive(Debug, Clone)]
struct SettlementSiteSource {
    source_id: Box<str>,
    source_name: Box<str>,
    anchor_name: Box<str>,
    region_id: Box<str>,
    area: GridRect,
    anchor_position: GridPosition,
    kind: SettlementSiteSourceKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EvaluatedSiteCandidate {
    source_id: Box<str>,
    name: Box<str>,
    region_id: Box<str>,
    source_kind: SettlementSiteSourceKind,
    placement_variant: StarterSettlementPlacementVariant,
    spawn_region: GridRect,
    settlement_position: GridPosition,
    settlement_area: GridRect,
    buildability_surplus: u32,
    connectivity_distance: u32,
    nearby_resource_distance: u32,
    water_access_distance: u32,
    long_haul_pressure_distance: u32,
    wildlife_separation: u32,
    envelope_fit_margin: u32,
    score: i64,
    preferred_failures: Vec<Box<str>>,
    tie_breaker: u64,
}

#[derive(Debug, Clone)]
struct CandidateEvaluationReport {
    candidates: Vec<EvaluatedSiteCandidate>,
    rejected: Vec<Box<str>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SiteScoringMetrics {
    buildability_surplus: u32,
    connectivity_distance: u32,
    nearby_resource_distance: u32,
    water_access_distance: u32,
    long_haul_pressure_distance: u32,
    wildlife_separation: u32,
    envelope_fit_margin: u32,
}

pub fn run_siting_stage(
    input: SitingStageInput<'_>,
) -> Result<SitingStageOutput, ScenarioLoadError> {
    let evaluation_report =
        evaluate_site_candidates(&input, input.start_policy.placement_profile())?;
    let player_start_candidates = evaluation_report
        .candidates
        .iter()
        .filter(|candidate| candidate.source_kind == SettlementSiteSourceKind::StarterPlateau)
        .collect::<Vec<_>>();
    let selection_pool = if player_start_candidates.is_empty() {
        evaluation_report.candidates.iter().collect::<Vec<_>>()
    } else {
        player_start_candidates
    };
    let preferred_candidates = selection_pool
        .iter()
        .copied()
        .filter(|candidate| candidate.preferred_failures.is_empty())
        .collect::<Vec<_>>();
    let fallback_used = preferred_candidates.is_empty();
    let selected = if fallback_used {
        selection_pool
            .into_iter()
            .max_by_key(|candidate| {
                (
                    candidate.score,
                    candidate.tie_breaker,
                    Reverse(candidate.settlement_position.0.y),
                    Reverse(candidate.settlement_position.0.x),
                )
            })
            .cloned()
            .expect("candidate evaluation should produce at least one candidate")
    } else {
        preferred_candidates
            .into_iter()
            .max_by_key(|candidate| {
                (
                    candidate.score,
                    candidate.tie_breaker,
                    Reverse(candidate.settlement_position.0.y),
                    Reverse(candidate.settlement_position.0.x),
                )
            })
            .cloned()
            .expect("preferred candidate list should not be empty")
    };
    Ok(SitingStageOutput {
        spawn_regions: spawn_regions_from_layout(
            input.macro_layout,
            input.spawn_region_registry,
            selected.spawn_region,
        ),
        settlement_position: selected.settlement_position,
        placement_variant: selected.placement_variant,
        settlement_candidates: settlement_candidates(&evaluation_report.candidates, &selected),
        diagnostics: siting_diagnostics(
            input.start_policy.placement_intent(),
            &selected,
            &evaluation_report.candidates,
            &evaluation_report.rejected,
            fallback_used,
        ),
        detail: siting_detail(
            &selected,
            input.start_policy.placement_intent(),
            fallback_used,
        ),
    })
}

fn siting_detail(
    selected: &EvaluatedSiteCandidate,
    placement_intent: ProceduralStartPlacementIntent,
    fallback_used: bool,
) -> ProceduralSitingDetail {
    ProceduralSitingDetail {
        site_candidate: selected.name.clone(),
        placement_intent: placement_intent.label().into(),
        placement_variant: selected.placement_variant.label().into_boxed_str(),
        spawn_region: ProvenanceGridRect::from(selected.spawn_region),
        settlement_position: ProvenanceGridPosition::from(selected.settlement_position),
        settlement_area: ProvenanceGridRect::from(selected.settlement_area),
        buildability_surplus: selected.buildability_surplus,
        connectivity_distance: selected.connectivity_distance,
        nearby_resource_distance: selected.nearby_resource_distance,
        water_access_distance: selected.water_access_distance,
        long_haul_pressure_distance: selected.long_haul_pressure_distance,
        wildlife_separation: selected.wildlife_separation,
        envelope_fit_margin: selected.envelope_fit_margin,
        fallback_used,
    }
}

fn evaluate_site_candidates(
    input: &SitingStageInput<'_>,
    placement_profile: &StarterSettlementPlacementProfile,
) -> Result<CandidateEvaluationReport, ScenarioLoadError> {
    let landscape_profile = input
        .preset
        .resolved_landscape_profile(input.requested_seed, input.attempt_index);
    let insets = landscape_profile
        .topology_bundle
        .starter_clearing
        .player_spawn_region_insets;
    let mut candidates = Vec::new();
    let mut rejected = Vec::new();

    for source in settlement_site_sources(input.macro_layout) {
        for placement in placement_profile.variants() {
            let placement_variant = placement.variant();
            let occupied_area = placement.occupied_area();
            let Some(base_anchor) =
                clamped_anchor_in_region(occupied_area, source.area, source.anchor_position)
            else {
                rejected.push(
                    format!(
                        "{} / {} / {}: {} envelope {:?} does not fit inside plateau {:?}",
                        source.source_name,
                        source.anchor_name,
                        placement_variant.label(),
                        input.start_policy.placement_intent().label(),
                        occupied_area,
                        source.area
                    )
                    .into_boxed_str(),
                );
                continue;
            };
            let base_settlement_area = anchored_area(occupied_area, base_anchor);
            let spawn_region =
                spawn_region_for_settlement_area(source.area, base_settlement_area, insets);
            if !spawn_region.contains(source.anchor_position) {
                rejected.push(
                    format!(
                        "{} / {} / {}: player spawn region {:?} does not preserve siting anchor {:?}",
                        source.source_name,
                        source.anchor_name,
                        placement_variant.label(),
                        spawn_region,
                        source.anchor_position
                    )
                    .into_boxed_str(),
                );
                continue;
            }
            let candidate_name = format!(
                "{} / {} / {}",
                source.source_name,
                source.anchor_name,
                placement_variant.label()
            );
            let settlement_position = placement_profile.jittered_anchor_in_region(
                base_anchor,
                spawn_region,
                placement_variant,
                splitmix64(
                    input.stage_seed
                        ^ stable_label_hash(&candidate_name)
                        ^ placement_variant.stable_hash()
                        ^ stable_position_hash(source.anchor_position),
                ),
            );
            let settlement_area = anchored_area(occupied_area, settlement_position);
            if candidates.iter().any(|candidate: &EvaluatedSiteCandidate| {
                candidate.source_id == source.source_id
                    && candidate.region_id == source.region_id
                    && candidate.source_kind == source.kind
                    && candidate.placement_variant == placement_variant
                    && candidate.settlement_position == settlement_position
                    && candidate.spawn_region == spawn_region
            }) {
                continue;
            }

            let metrics = SiteScoringMetrics {
                buildability_surplus: area_cells(spawn_region)
                    .saturating_sub(area_cells(settlement_area)),
                connectivity_distance: corridor_reach_distance(spawn_region, input.macro_layout),
                nearby_resource_distance: starter_support_distance(
                    settlement_position,
                    input.macro_layout,
                )?,
                water_access_distance: water_access_distance(spawn_region, input.macro_layout),
                long_haul_pressure_distance: long_haul_pressure_distance(
                    settlement_position,
                    input.macro_layout,
                )?,
                wildlife_separation: nearest_rect_distance(
                    spawn_region,
                    input
                        .macro_layout
                        .wildlife_habitat_regions()
                        .filter(|region| {
                            region.wildlife_family_id()
                                == Some(FOREST_EDGE_WILDLIFE_HABITAT_FAMILY_ID)
                        })
                        .map(|region| region.area),
                ),
                envelope_fit_margin: rect_fit_margin(spawn_region, settlement_area),
            };
            let preferred_failures = preferred_failures(metrics);
            let score = site_score(source.kind, metrics);
            candidates.push(EvaluatedSiteCandidate {
                source_id: source.source_id.clone(),
                name: candidate_name.clone().into_boxed_str(),
                region_id: source.region_id.clone(),
                source_kind: source.kind,
                placement_variant,
                spawn_region,
                settlement_position,
                settlement_area,
                buildability_surplus: metrics.buildability_surplus,
                connectivity_distance: metrics.connectivity_distance,
                nearby_resource_distance: metrics.nearby_resource_distance,
                water_access_distance: metrics.water_access_distance,
                long_haul_pressure_distance: metrics.long_haul_pressure_distance,
                wildlife_separation: metrics.wildlife_separation,
                envelope_fit_margin: metrics.envelope_fit_margin,
                score,
                preferred_failures,
                tie_breaker: splitmix64(
                    input.stage_seed
                        ^ stable_label_hash(&candidate_name)
                        ^ stable_position_hash(settlement_position)
                        ^ placement_variant.stable_hash(),
                ),
            });
        }
    }

    if candidates.is_empty() {
        let reason = if rejected.is_empty() {
            "generated layout did not yield any settlement site candidates".to_string()
        } else {
            format!(
                "generated layout did not yield any settlement site candidates; rejected={}",
                rejected
                    .iter()
                    .map(|entry| entry.as_ref())
                    .collect::<Vec<_>>()
                    .join(" | ")
            )
        };
        return Err(ScenarioLoadError::InvalidDefinition {
            scenario_id: input.preset.id().into(),
            path: input.scenario_path.into(),
            reason: reason.into_boxed_str(),
        });
    }

    Ok(CandidateEvaluationReport {
        candidates,
        rejected,
    })
}

fn siting_diagnostics(
    placement_intent: ProceduralStartPlacementIntent,
    selected: &EvaluatedSiteCandidate,
    candidates: &[EvaluatedSiteCandidate],
    rejected: &[Box<str>],
    fallback_used: bool,
) -> Vec<Box<str>> {
    let mut diagnostics = Vec::new();
    diagnostics.push(
        format!(
            "selected `{}` intent={} source_kind={} region={} anchor {:?} score={} buildability_surplus={} corridor_reach_distance={} starter_support_distance={} water_access_distance={} long_haul_pressure_distance={} wildlife_separation={} envelope_fit_margin={}{}",
            selected.name,
            placement_intent.label(),
            settlement_site_source_kind_label(selected.source_kind),
            selected.region_id,
            selected.settlement_position,
            selected.score,
            selected.buildability_surplus,
            selected.connectivity_distance,
            selected.nearby_resource_distance,
            selected.water_access_distance,
            selected.long_haul_pressure_distance,
            selected.wildlife_separation,
            selected.envelope_fit_margin,
            if fallback_used {
                " (fallback: no candidate satisfied preferred thresholds)"
            } else {
                ""
            }
        )
        .into_boxed_str(),
    );

    let mut rejected_summaries = candidates
        .iter()
        .filter(|candidate| {
            candidate.spawn_region != selected.spawn_region
                || candidate.settlement_position != selected.settlement_position
        })
        .map(candidate_rejection_summary)
        .collect::<Vec<_>>();
    rejected_summaries.extend(rejected.iter().cloned().map(String::from));
    if !rejected_summaries.is_empty() {
        diagnostics.push(
            format!(
                "rejected_candidates={}",
                rejected_summaries
                    .into_iter()
                    .take(6)
                    .collect::<Vec<_>>()
                    .join(" | ")
            )
            .into_boxed_str(),
        );
    }

    diagnostics
}

fn candidate_rejection_summary(candidate: &EvaluatedSiteCandidate) -> String {
    let reason = if candidate.preferred_failures.is_empty() {
        "lower siting score than selected candidate".to_string()
    } else {
        candidate
            .preferred_failures
            .iter()
            .map(|reason| reason.as_ref())
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "`{}` source_kind={} region={} spawn_region {:?} anchor {:?}: {} (score={} buildability_surplus={} corridor_reach_distance={} starter_support_distance={} water_access_distance={} long_haul_pressure_distance={} wildlife_separation={} envelope_fit_margin={})",
        candidate.name,
        settlement_site_source_kind_label(candidate.source_kind),
        candidate.region_id,
        candidate.spawn_region,
        candidate.settlement_position,
        reason,
        candidate.score,
        candidate.buildability_surplus,
        candidate.connectivity_distance,
        candidate.nearby_resource_distance,
        candidate.water_access_distance,
        candidate.long_haul_pressure_distance,
        candidate.wildlife_separation,
        candidate.envelope_fit_margin,
    )
}

fn preferred_failures(metrics: SiteScoringMetrics) -> Vec<Box<str>> {
    let mut failures = Vec::new();
    if metrics.buildability_surplus < MIN_PREFERRED_BUILDABILITY_SURPLUS {
        failures.push(
            format!(
                "buildability surplus {} is below preferred minimum {MIN_PREFERRED_BUILDABILITY_SURPLUS}",
                metrics.buildability_surplus
            )
            .into_boxed_str(),
        );
    }
    if metrics.connectivity_distance > MAX_PREFERRED_CONNECTIVITY_DISTANCE {
        failures.push(
            format!(
                "connectivity distance {} exceeds preferred maximum {MAX_PREFERRED_CONNECTIVITY_DISTANCE}",
                metrics.connectivity_distance
            )
            .into_boxed_str(),
        );
    }
    if metrics.nearby_resource_distance > MAX_PREFERRED_NEARBY_RESOURCE_DISTANCE {
        failures.push(
            format!(
                "starter support distance {} exceeds preferred maximum {MAX_PREFERRED_NEARBY_RESOURCE_DISTANCE}",
                metrics.nearby_resource_distance
            )
            .into_boxed_str(),
        );
    }
    if metrics.water_access_distance > MAX_PREFERRED_WATER_ACCESS_DISTANCE {
        failures.push(
            format!(
                "water access distance {} exceeds preferred maximum {MAX_PREFERRED_WATER_ACCESS_DISTANCE}",
                metrics.water_access_distance
            )
            .into_boxed_str(),
        );
    }
    if metrics.wildlife_separation < MIN_PREFERRED_WILDLIFE_SEPARATION {
        failures.push(
            format!(
                "wildlife separation {} is below preferred minimum {MIN_PREFERRED_WILDLIFE_SEPARATION}",
                metrics.wildlife_separation
            )
            .into_boxed_str(),
        );
    }
    if metrics.envelope_fit_margin < MIN_PREFERRED_ENVELOPE_FIT_MARGIN {
        failures.push(
            format!(
                "envelope fit margin {} is below preferred minimum {MIN_PREFERRED_ENVELOPE_FIT_MARGIN}",
                metrics.envelope_fit_margin
            )
            .into_boxed_str(),
        );
    }
    failures
}

fn site_score(source_kind: SettlementSiteSourceKind, metrics: SiteScoringMetrics) -> i64 {
    source_kind_selection_bonus(source_kind)
        + i64::from(metrics.buildability_surplus) * 2
        + i64::from(metrics.wildlife_separation) * 4
        + i64::from(metrics.envelope_fit_margin) * 6
        - i64::from(metrics.connectivity_distance) * 3
        - i64::from(metrics.nearby_resource_distance) * 2
        - i64::from(metrics.water_access_distance) * 2
        - i64::from(metrics.long_haul_pressure_distance)
}

fn starter_support_distance(
    settlement_position: GridPosition,
    layout: &GeneratedMacroLayout,
) -> Result<u32, ScenarioLoadError> {
    [
        GeneratedResourceBandKind::NearbySticks,
        GeneratedResourceBandKind::NearbyFallenTimber,
        GeneratedResourceBandKind::NearbyBerries,
        GeneratedResourceBandKind::NearbyFishing,
    ]
    .into_iter()
    .map(|kind| {
        layout
            .resource_band(kind)
            .and_then(|band| {
                band.positions
                    .iter()
                    .map(|position| settlement_position.manhattan_distance(*position))
                    .min()
            })
            .ok_or_else(|| ScenarioLoadError::CatalogLoadFailed {
                message: format!("missing generated siting resource band `{kind:?}`")
                    .into_boxed_str(),
            })
    })
    .sum()
}

fn long_haul_pressure_distance(
    settlement_position: GridPosition,
    layout: &GeneratedMacroLayout,
) -> Result<u32, ScenarioLoadError> {
    [
        GeneratedResourceBandKind::FartherSticks,
        GeneratedResourceBandKind::FartherFallenTimber,
        GeneratedResourceBandKind::FartherBerries,
        GeneratedResourceBandKind::FartherFishing,
        GeneratedResourceBandKind::FrontierFallenTimber,
        GeneratedResourceBandKind::FrontierBerries,
        GeneratedResourceBandKind::FrontierFishing,
        GeneratedResourceBandKind::FarStoneRidge,
    ]
    .into_iter()
    .filter_map(|kind| {
        layout.resource_band(kind).and_then(|band| {
            band.positions
                .iter()
                .map(|position| settlement_position.manhattan_distance(*position))
                .min()
        })
    })
    .min()
    .ok_or_else(|| ScenarioLoadError::CatalogLoadFailed {
        message: "missing generated siting long-haul pressure anchors".into(),
    })
}

fn settlement_site_sources(layout: &GeneratedMacroLayout) -> Vec<SettlementSiteSource> {
    let mut sources = layout
        .buildable_plateaus
        .iter()
        .filter_map(|plateau| {
            let siting_anchor = layout.starter_siting_anchor_for_plateau(plateau.area)?;
            Some(SettlementSiteSource {
                source_id: stable_siting_id("starter_plateau", plateau.name.as_ref()),
                source_name: plateau.name.clone(),
                anchor_name: siting_anchor.name.clone(),
                region_id: layout
                    .protected_basin_regions()
                    .filter_map(|region| {
                        region
                            .region_id
                            .as_ref()
                            .filter(|_| overlap_area(region.area, plateau.area) > 0)
                            .cloned()
                    })
                    .next()
                    .unwrap_or_else(|| candidate_region_id(layout, plateau.area)),
                area: plateau.area,
                anchor_position: siting_anchor.position,
                kind: SettlementSiteSourceKind::StarterPlateau,
            })
        })
        .collect::<Vec<_>>();
    sources.extend(layout.frontier_band_regions().filter_map(|region| {
        let region_id = region.region_id.as_ref()?;
        let anchor = layout
            .frontier_band_focus_anchors()
            .filter(|anchor| anchor.region_id.as_deref() == Some(region_id.as_ref()))
            .min_by_key(|anchor| {
                anchor
                    .position
                    .manhattan_distance(rect_center_cell(region.area))
            });
        Some(SettlementSiteSource {
            source_id: stable_siting_id("frontier_band", region.id.as_ref()),
            source_name: region.name.clone(),
            anchor_name: anchor
                .map(|anchor| anchor.name.clone())
                .unwrap_or_else(|| region.name.clone()),
            region_id: region_id.clone(),
            area: region.area,
            anchor_position: anchor
                .map(|anchor| anchor.position)
                .unwrap_or_else(|| rect_center_cell(region.area)),
            kind: SettlementSiteSourceKind::FrontierBand,
        })
    }));
    sources
}

fn candidate_region_id(layout: &GeneratedMacroLayout, area: GridRect) -> Box<str> {
    layout
        .topology_regions
        .iter()
        .filter_map(|region| {
            region
                .region_id
                .as_ref()
                .map(|region_id| (region_id.clone(), overlap_area(region.area, area)))
        })
        .max_by_key(|(_, overlap)| *overlap)
        .map(|(region_id, _)| region_id)
        .unwrap_or_else(|| "starter_clearing".into())
}

fn overlap_area(left: GridRect, right: GridRect) -> u32 {
    let left_max = left.max_exclusive();
    let right_max = right.max_exclusive();
    let width = (left_max.x.min(right_max.x) - left.min.x.max(right.min.x)).max(0);
    let height = (left_max.y.min(right_max.y) - left.min.y.max(right.min.y)).max(0);
    u32::try_from(width.saturating_mul(height)).unwrap_or_default()
}

fn corridor_reach_distance(origin: GridRect, layout: &GeneratedMacroLayout) -> u32 {
    nearest_rect_distance(
        origin,
        layout
            .traversal_corridors
            .iter()
            .map(|corridor| corridor.area)
            .chain(layout.region_corridors.iter().map(|corridor| corridor.area)),
    )
}

fn water_access_distance(origin: GridRect, layout: &GeneratedMacroLayout) -> u32 {
    nearest_rect_distance(
        origin,
        layout
            .water_regions()
            .chain(layout.water_access_lane_regions().map(|region| region.area)),
    )
}

fn settlement_candidates(
    candidates: &[EvaluatedSiteCandidate],
    selected: &EvaluatedSiteCandidate,
) -> Vec<GeneratedSettlementCandidate> {
    let mut best_by_source = BTreeMap::<Box<str>, EvaluatedSiteCandidate>::new();
    for candidate in candidates {
        let replace = best_by_source
            .get(candidate.source_id.as_ref())
            .is_none_or(|existing| candidate_rank_key(candidate) > candidate_rank_key(existing));
        if replace {
            best_by_source.insert(candidate.source_id.clone(), candidate.clone());
        }
    }
    let mut collapsed = best_by_source.into_values().collect::<Vec<_>>();
    collapsed.sort_by_key(|candidate| std::cmp::Reverse(candidate_rank_key(candidate)));
    collapsed
        .into_iter()
        .map(|candidate| {
            let selected_start = candidate.source_id == selected.source_id
                && candidate.settlement_position == selected.settlement_position;
            GeneratedSettlementCandidate {
                id: stable_siting_id("settlement_candidate", candidate.name.as_ref()),
                name: candidate.name.clone(),
                region_id: candidate.region_id.clone(),
                position: candidate.settlement_position,
                area: candidate.spawn_region,
                selected_start,
                tags: settlement_candidate_tags(&candidate, selected_start),
            }
        })
        .collect()
}

fn candidate_rank_key(candidate: &EvaluatedSiteCandidate) -> (bool, i64, u64, i32, i32) {
    (
        candidate.preferred_failures.is_empty(),
        candidate.score,
        candidate.tie_breaker,
        candidate.settlement_position.0.y,
        candidate.settlement_position.0.x,
    )
}

fn settlement_candidate_tags(
    candidate: &EvaluatedSiteCandidate,
    selected_start: bool,
) -> Box<[Box<str>]> {
    boxed_tags([
        "generated".to_string(),
        settlement_site_source_kind_tag(candidate.source_kind).to_string(),
        format!("region:{}", candidate.region_id),
        if candidate.preferred_failures.is_empty() {
            "preferred_candidate".to_string()
        } else {
            "fallback_candidate".to_string()
        },
        if selected_start {
            "selected_start".to_string()
        } else {
            "alternate_candidate".to_string()
        },
    ])
}

fn source_kind_selection_bonus(source_kind: SettlementSiteSourceKind) -> i64 {
    match source_kind {
        SettlementSiteSourceKind::StarterPlateau => STARTER_SITE_SELECTION_BONUS,
        SettlementSiteSourceKind::FrontierBand => EXPANSION_SITE_SELECTION_BONUS,
    }
}

fn settlement_site_source_kind_label(source_kind: SettlementSiteSourceKind) -> &'static str {
    match source_kind {
        SettlementSiteSourceKind::StarterPlateau => "starter_plateau",
        SettlementSiteSourceKind::FrontierBand => "frontier_band",
    }
}

fn settlement_site_source_kind_tag(source_kind: SettlementSiteSourceKind) -> &'static str {
    settlement_site_source_kind_label(source_kind)
}

fn stable_siting_id(prefix: &str, label: &str) -> Box<str> {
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
    id.trim_end_matches('_').to_string().into_boxed_str()
}

fn boxed_tags(tags: impl IntoIterator<Item = String>) -> Box<[Box<str>]> {
    let mut tags = tags.into_iter().collect::<Vec<_>>();
    tags.sort();
    tags.dedup();
    tags.into_iter()
        .map(Box::<str>::from)
        .collect::<Vec<_>>()
        .into_boxed_slice()
}

fn clamped_anchor_in_region(
    occupied_area: GridRect,
    region: GridRect,
    target: GridPosition,
) -> Option<GridPosition> {
    if occupied_area.size.x > region.size.x || occupied_area.size.y > region.size.y {
        return None;
    }

    let occupied_center = rect_center_cell(occupied_area);
    let desired_anchor_x = target.0.x - occupied_center.0.x;
    let desired_anchor_y = target.0.y - occupied_center.0.y;
    let min_anchor_x = region.min.x - occupied_area.min.x;
    let max_anchor_x = region.max_exclusive().x - occupied_area.max_exclusive().x;
    let min_anchor_y = region.min.y - occupied_area.min.y;
    let max_anchor_y = region.max_exclusive().y - occupied_area.max_exclusive().y;

    Some(GridPosition::new(
        clamp_axis_start(desired_anchor_x, min_anchor_x, max_anchor_x),
        clamp_axis_start(desired_anchor_y, min_anchor_y, max_anchor_y),
    ))
}

fn spawn_region_for_settlement_area(
    plateau: GridRect,
    settlement_area: GridRect,
    insets: RectInsets,
) -> GridRect {
    let desired_width = settlement_area
        .size
        .x
        .saturating_add(insets.left)
        .saturating_add(insets.right)
        .min(plateau.size.x);
    let desired_height = settlement_area
        .size
        .y
        .saturating_add(insets.top)
        .saturating_add(insets.bottom)
        .min(plateau.size.y);
    let desired_min_x = settlement_area.min.x - i32::try_from(insets.left).unwrap_or_default();
    let desired_min_y = settlement_area.min.y - i32::try_from(insets.top).unwrap_or_default();
    let min_x = clamp_axis_start(
        desired_min_x,
        plateau.min.x,
        plateau.max_exclusive().x - i32::try_from(desired_width).unwrap_or_default(),
    );
    let min_y = clamp_axis_start(
        desired_min_y,
        plateau.min.y,
        plateau.max_exclusive().y - i32::try_from(desired_height).unwrap_or_default(),
    );

    GridRect::new(min_x, min_y, desired_width, desired_height)
}

fn spawn_regions_from_layout(
    layout: &GeneratedMacroLayout,
    spawn_region_registry: &SpawnRegionRegistry,
    player_spawn_region: GridRect,
) -> Vec<OwnedSpawnRegionSpec> {
    let mut spawn_regions = Vec::with_capacity(layout.spawn_regions.len() + 1);
    spawn_regions.push(OwnedSpawnRegionSpec::new(
        "Player Start Region",
        spawn_region_registry.settlement_start(),
        player_spawn_region,
        Some(SettlementSpawnSlot(0)),
    ));
    spawn_regions.extend(layout.spawn_regions.iter().map(|region| {
        OwnedSpawnRegionSpec::new(
            region.name.clone(),
            spawn_region_registry.wildlife_habitat(),
            region.area,
            None,
        )
    }));
    spawn_regions
}

fn area_cells(area: GridRect) -> u32 {
    area.size.x.saturating_mul(area.size.y)
}

fn nearest_rect_distance(origin: GridRect, targets: impl Iterator<Item = GridRect>) -> u32 {
    targets
        .map(|target| rect_distance(origin, target))
        .min()
        .unwrap_or(u32::MAX)
}

fn rect_distance(a: GridRect, b: GridRect) -> u32 {
    let a_max = a.max_exclusive();
    let b_max = b.max_exclusive();
    let dx = if a_max.x <= b.min.x {
        b.min.x.saturating_sub(a_max.x)
    } else if b_max.x <= a.min.x {
        a.min.x.saturating_sub(b_max.x)
    } else {
        0
    };
    let dy = if a_max.y <= b.min.y {
        b.min.y.saturating_sub(a_max.y)
    } else if b_max.y <= a.min.y {
        a.min.y.saturating_sub(b_max.y)
    } else {
        0
    };

    u32::try_from(dx.saturating_add(dy)).unwrap_or_default()
}

fn rect_fit_margin(container: GridRect, inner: GridRect) -> u32 {
    let container_max = container.max_exclusive();
    let inner_max = inner.max_exclusive();
    [
        inner.min.x.saturating_sub(container.min.x),
        inner.min.y.saturating_sub(container.min.y),
        container_max.x.saturating_sub(inner_max.x),
        container_max.y.saturating_sub(inner_max.y),
    ]
    .into_iter()
    .filter_map(|margin| u32::try_from(margin).ok())
    .min()
    .unwrap_or_default()
}

fn anchored_area(area: GridRect, anchor: GridPosition) -> GridRect {
    GridRect::from_min_max_exclusive(
        area.min + anchor.coords(),
        area.max_exclusive() + anchor.coords(),
    )
}

fn rect_center_cell(rect: GridRect) -> GridPosition {
    GridPosition::new(
        rect.min.x + i32::try_from(rect.size.x.saturating_sub(1) / 2).unwrap_or_default(),
        rect.min.y + i32::try_from(rect.size.y.saturating_sub(1) / 2).unwrap_or_default(),
    )
}

fn clamp_axis_start(value: i32, min: i32, max: i32) -> i32 {
    if max < min {
        min
    } else {
        value.clamp(min, max)
    }
}

fn stable_label_hash(label: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in label.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn stable_position_hash(position: GridPosition) -> u64 {
    splitmix64(
        (u64::try_from(position.0.x).unwrap_or_default() << 32)
            ^ u64::try_from(position.0.y).unwrap_or_default(),
    )
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::world::bootstrap::{
        ProceduralGenerationStage, preset_ids, start_policies::ProceduralStartPolicyRegistry,
    };

    #[test]
    fn siting_stage_keeps_seeded_settlement_inside_player_region() {
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let provenance = preset
            .generation_provenance(42, 0)
            .expect("siting test should derive provenance");
        let macro_layout = super::super::topology::run_topology_stage(
            super::super::topology::TopologyStageInput {
                preset,
                requested_seed: provenance.request.requested_seed(),
                attempt_index: provenance.attempt_index,
                stage_seed: provenance
                    .stream_seed(ProceduralGenerationStage::Topology)
                    .expect("topology seed should exist"),
                terrain_registry: crate::gameplay::world::TerrainRegistry::shared(),
            },
        )
        .macro_layout;
        let output = run_siting_stage(SitingStageInput {
            preset,
            start_policy: preset.start_policy(),
            requested_seed: provenance.request.requested_seed(),
            attempt_index: provenance.attempt_index,
            macro_layout: &macro_layout,
            stage_seed: provenance
                .stream_seed(ProceduralGenerationStage::Siting)
                .expect("siting seed should exist"),
            spawn_region_registry: SpawnRegionRegistry::shared(),
            scenario_path: "procedural start preset `bounded_v1`",
        })
        .expect("siting stage should succeed");

        let player_region = output
            .spawn_regions
            .iter()
            .find(|region| region.slot == Some(SettlementSpawnSlot(0)))
            .expect("player spawn region should exist")
            .area;

        assert_eq!(output.spawn_regions.len(), 6);
        assert!(player_region.contains(output.settlement_position));
        assert!(
            macro_layout
                .buildable_plateau_containing_rect(player_region)
                .is_some()
        );
        let plateau = macro_layout
            .buildable_plateau_containing_rect(player_region)
            .expect("player region should map to a buildable plateau");
        let siting_anchor = macro_layout
            .starter_siting_anchor_for_plateau(plateau.area)
            .expect("selected plateau should keep its siting anchor");
        assert!(player_region.contains(siting_anchor.position));
        assert!(
            output
                .detail
                .site_candidate
                .contains(siting_anchor.name.as_ref())
        );
        assert!(player_region.contains_rect(GridRect::new(
            output.detail.settlement_area.x,
            output.detail.settlement_area.y,
            output.detail.settlement_area.width,
            output.detail.settlement_area.height,
        )));
        assert!(
            output
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.contains("intent=seeded_structures"))
        );
        assert_eq!(output.detail.placement_intent.as_ref(), "seeded_structures");
        assert!(output.settlement_candidates.len() >= 2);
        assert!(output.settlement_candidates.iter().any(|candidate| {
            !candidate.selected_start
                && candidate.region_id.as_ref() != "opening_basin"
                && candidate
                    .tags
                    .iter()
                    .any(|tag| tag.as_ref() == "frontier_band")
        }));
    }

    #[test]
    fn siting_stage_evaluates_multiple_candidates_for_split_plateau_layout() {
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let macro_layout = preset.generate_macro_layout(3, 0, 3);
        assert_eq!(
            macro_layout.starter_clearing_variant_id.as_ref(),
            "split_plateau_v1"
        );

        let report = evaluate_site_candidates(
            &SitingStageInput {
                preset,
                start_policy: preset.start_policy(),
                requested_seed: 3,
                attempt_index: 0,
                macro_layout: &macro_layout,
                stage_seed: 77,
                spawn_region_registry: SpawnRegionRegistry::shared(),
                scenario_path: "procedural start preset `bounded_v1`",
            },
            preset.start_policy().placement_profile(),
        )
        .expect("split plateau siting candidates should evaluate");

        assert!(report.candidates.len() >= 3);
        assert!(
            report
                .candidates
                .iter()
                .all(|candidate| candidate.name.contains("Siting Candidate"))
        );
        assert!(report.candidates.iter().any(|candidate| {
            candidate.name.contains("Secondary Expansion Plateau")
                && !candidate.preferred_failures.is_empty()
        }));
    }

    #[test]
    fn siting_stage_accepts_blank_start_spawn_only_intent() {
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let blank_policy = ProceduralStartPolicyRegistry::shared()
            .policy("blank_start_v1")
            .expect("blank start policy should exist");
        let provenance = preset
            .generation_provenance(42, 0)
            .expect("blank siting test should derive provenance");
        let macro_layout = preset.generate_macro_layout(
            provenance.request.requested_seed(),
            provenance.attempt_index,
            provenance
                .stream_seed(ProceduralGenerationStage::Topology)
                .expect("topology seed should exist"),
        );

        let output = run_siting_stage(SitingStageInput {
            preset,
            start_policy: blank_policy,
            requested_seed: provenance.request.requested_seed(),
            attempt_index: provenance.attempt_index,
            macro_layout: &macro_layout,
            stage_seed: provenance
                .stream_seed(ProceduralGenerationStage::Siting)
                .expect("siting seed should exist"),
            spawn_region_registry: SpawnRegionRegistry::shared(),
            scenario_path: "procedural start preset `bounded_v1`",
        })
        .expect("blank siting stage should succeed");

        let player_region = output
            .spawn_regions
            .iter()
            .find(|region| region.slot == Some(SettlementSpawnSlot(0)))
            .expect("player spawn region should exist")
            .area;

        assert_eq!(output.detail.placement_intent.as_ref(), "spawn_only");
        assert!(player_region.contains_rect(GridRect::new(
            output.detail.settlement_area.x,
            output.detail.settlement_area.y,
            output.detail.settlement_area.width,
            output.detail.settlement_area.height,
        )));
        assert!(
            output
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.contains("intent=spawn_only"))
        );
    }
}
