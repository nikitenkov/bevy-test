use std::cmp::Reverse;

use strum::Display;

use super::super::landscape_archetypes::{
    ProceduralFoodClusterPolicy, ProceduralForestRecoveryMetadata,
};
use super::super::layout::{GeneratedMacroLayout, GeneratedResourceBandKind, rect_center_cell};
use super::super::owned::OwnedResourceNodeSpec;
use super::super::presets::ProceduralEcologyPacingBundle;
use crate::gameplay::world::{GridPosition, GridRect};
use crate::prelude::*;

#[derive(Clone, Copy)]
pub struct ResourcesStageInput<'a> {
    pub ecology_pacing: &'a ProceduralEcologyPacingBundle,
    pub macro_layout: &'a GeneratedMacroLayout,
    pub stage_seed: u64,
    pub settlement_position: GridPosition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedResourceNodeGroup {
    pub kind: GeneratedResourceBandKind,
    pub node_id: Box<str>,
    pub positions: Box<[GridPosition]>,
    pub amount_per_node: u32,
    pub minimum_accessible_nodes: usize,
    pub material_expeditions: Box<[GeneratedMaterialExpedition]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourcesStageOutput {
    pub resource_nodes: Vec<OwnedResourceNodeSpec>,
    pub forest_stands: Vec<GeneratedForestStandPlan>,
    pub diagnostics: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedForestStandPlan {
    pub area: GridRect,
    pub node_id: Box<str>,
    pub amount_per_node: u32,
    pub recovery: ProceduralForestRecoveryMetadata,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Display)]
#[strum(serialize_all = "snake_case")]
pub enum GeneratedMaterialExpeditionPhase {
    Primary,
    FollowUp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedMaterialExpedition {
    pub phase: GeneratedMaterialExpeditionPhase,
    pub positions: Box<[GridPosition]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PlannedBandPlacement {
    positions: Box<[GridPosition]>,
    material_expeditions: Box<[GeneratedMaterialExpedition]>,
}

pub fn planned_resource_node_groups(
    input: ResourcesStageInput<'_>,
) -> Vec<GeneratedResourceNodeGroup> {
    let mut occupied_positions = Vec::<GridPosition>::new();
    input
        .ecology_pacing
        .resource_bands
        .iter()
        .map(|band| {
            let mut placement = planned_positions_for_band(
                band,
                input.macro_layout,
                input.stage_seed,
                input.settlement_position,
            );
            if band.material_expedition_policy().is_none() {
                placement.positions = resolve_resource_position_conflicts(
                    band.kind,
                    placement.positions.as_ref(),
                    input.macro_layout,
                    input.settlement_position,
                    input.stage_seed,
                    &occupied_positions,
                );
            }
            occupied_positions.extend(placement.positions.iter().copied());

            GeneratedResourceNodeGroup {
                kind: band.kind,
                node_id: band.node_id().into(),
                positions: placement.positions,
                amount_per_node: band.amount_per_node,
                minimum_accessible_nodes: band.minimum_accessible_nodes(),
                material_expeditions: placement.material_expeditions,
            }
        })
        .collect()
}

fn resolve_resource_position_conflicts(
    kind: GeneratedResourceBandKind,
    desired_positions: &[GridPosition],
    layout: &GeneratedMacroLayout,
    settlement_position: GridPosition,
    stage_seed: u64,
    occupied_positions: &[GridPosition],
) -> Box<[GridPosition]> {
    let mut selected = Vec::<GridPosition>::new();
    for position in desired_positions.iter().copied() {
        if !occupied_positions.contains(&position) && !selected.contains(&position) {
            selected.push(position);
        }
    }
    if selected.len() == desired_positions.len() {
        return selected.into_boxed_slice();
    }

    let mut candidates =
        conflict_candidate_positions_for_band(kind, layout, settlement_position, stage_seed);
    candidates.sort_unstable_by_key(|position| {
        let anchor_distance = desired_positions
            .iter()
            .map(|desired| desired.manhattan_distance(*position))
            .min()
            .unwrap_or_default();
        (
            anchor_distance,
            seeded_position_hash(
                mix_seed(stage_seed, kind_seed_offset(kind) ^ 0xAB0),
                *position,
            ),
            position.0.y,
            position.0.x,
        )
    });

    for position in candidates {
        if !occupied_positions.contains(&position) && !selected.contains(&position) {
            selected.push(position);
            if selected.len() == desired_positions.len() {
                break;
            }
        }
    }

    if selected.len() < desired_positions.len() {
        for position in desired_positions.iter().copied() {
            if !selected.contains(&position) {
                selected.push(position);
                if selected.len() == desired_positions.len() {
                    break;
                }
            }
        }
    }

    selected.sort_unstable_by_key(|position| (position.0.y, position.0.x));
    selected.into_boxed_slice()
}

fn conflict_candidate_positions_for_band(
    kind: GeneratedResourceBandKind,
    layout: &GeneratedMacroLayout,
    settlement_position: GridPosition,
    _stage_seed: u64,
) -> Vec<GridPosition> {
    match kind {
        GeneratedResourceBandKind::NearbyBerries
        | GeneratedResourceBandKind::NearbyBarley
        | GeneratedResourceBandKind::FartherBerries
        | GeneratedResourceBandKind::FartherBarley
        | GeneratedResourceBandKind::FrontierBerries => {
            berry_cluster_candidates(kind, layout, settlement_position)
        }
        GeneratedResourceBandKind::FrontierBarley => {
            berry_cluster_candidates(kind, layout, settlement_position)
        }
        GeneratedResourceBandKind::NearbyFishing
        | GeneratedResourceBandKind::FartherFishing
        | GeneratedResourceBandKind::FrontierFishing => {
            fishing_cluster_candidates(kind, layout, settlement_position)
        }
        _ => layout
            .resource_band(kind)
            .map(|band| band.positions.to_vec())
            .unwrap_or_default(),
    }
}

fn planned_positions_for_band(
    band: &crate::gameplay::world::bootstrap::landscape_archetypes::ProceduralResourceBand,
    macro_layout: &GeneratedMacroLayout,
    stage_seed: u64,
    settlement_position: GridPosition,
) -> PlannedBandPlacement {
    if let Some(policy) = band.material_expedition_policy() {
        return generate_material_expedition_positions(
            band,
            policy,
            macro_layout,
            stage_seed,
            settlement_position,
        );
    }

    match band.food_cluster_policy() {
        Some(policy) => PlannedBandPlacement {
            positions: generate_cluster_positions(
                band.kind,
                policy,
                macro_layout,
                settlement_position,
                stage_seed,
            ),
            material_expeditions: Box::default(),
        },
        None => PlannedBandPlacement {
            positions: generate_non_food_positions(band, macro_layout, stage_seed),
            material_expeditions: Box::default(),
        },
    }
}

fn generate_non_food_positions(
    band: &crate::gameplay::world::bootstrap::landscape_archetypes::ProceduralResourceBand,
    macro_layout: &GeneratedMacroLayout,
    stage_seed: u64,
) -> Box<[GridPosition]> {
    generate_wood_band_positions(band, macro_layout, stage_seed)
        .unwrap_or_else(|| band.generated_positions(macro_layout))
}

fn generate_wood_band_positions(
    band: &crate::gameplay::world::bootstrap::landscape_archetypes::ProceduralResourceBand,
    macro_layout: &GeneratedMacroLayout,
    stage_seed: u64,
) -> Option<Box<[GridPosition]>> {
    let family_seed = mix_seed(stage_seed, wood_family_seed_offset(band.family_id()));
    let candidates = match band.family_id() {
        "starter_salvage_sticks_v1"
        | "starter_salvage_timber_v1"
        | "midrange_salvage_sticks_v1"
        | "midrange_salvage_timber_v1"
        | "frontier_salvage_timber_v1" => band.generated_positions(macro_layout).into_vec(),
        _ => return None,
    };
    debug_assert!(
        !candidates.is_empty(),
        "wood band family `{}` produced no candidate positions",
        band.family_id()
    );
    if candidates.is_empty() {
        return Some(Vec::new().into_boxed_slice());
    }

    let clearing_center = rect_center_cell(macro_layout.starter_clearing);
    let mut ranked = candidates;
    ranked.sort_unstable_by_key(|position| {
        (
            wood_family_side_priority(band.kind, macro_layout, *position),
            wood_family_distance_priority(band.kind, clearing_center, *position),
            seeded_position_hash(family_seed, *position),
            position.0.y,
            position.0.x,
        )
    });
    ranked.truncate(1);
    Some(ranked.into_boxed_slice())
}

fn wood_family_seed_offset(family_id: &str) -> u64 {
    match family_id {
        "starter_salvage_sticks_v1" => 0x110,
        "starter_salvage_timber_v1" => 0x120,
        "midrange_salvage_sticks_v1" => 0x130,
        "midrange_salvage_timber_v1" => 0x140,
        "frontier_salvage_timber_v1" => 0x150,
        _ => 0,
    }
}

fn wood_family_distance_priority(
    kind: GeneratedResourceBandKind,
    clearing_center: GridPosition,
    position: GridPosition,
) -> u32 {
    let distance = clearing_center.manhattan_distance(position);
    match kind {
        GeneratedResourceBandKind::NearbySticks | GeneratedResourceBandKind::NearbyFallenTimber => {
            distance
        }
        GeneratedResourceBandKind::FartherSticks
        | GeneratedResourceBandKind::FartherFallenTimber
        | GeneratedResourceBandKind::FrontierFallenTimber => u32::MAX.saturating_sub(distance),
        _ => 0,
    }
}

fn wood_family_side_priority(
    kind: GeneratedResourceBandKind,
    macro_layout: &GeneratedMacroLayout,
    position: GridPosition,
) -> u8 {
    if !matches!(
        kind,
        GeneratedResourceBandKind::FartherSticks
            | GeneratedResourceBandKind::FartherFallenTimber
            | GeneratedResourceBandKind::FrontierFallenTimber
    ) {
        return 0;
    }

    let clearing_center = rect_center_cell(macro_layout.starter_clearing);
    let candidate_is_north = position.0.y <= clearing_center.0.y;
    match macro_layout.timber_stand_composition {
        super::super::layout::GeneratedTimberStandComposition::Balanced => 0,
        super::super::layout::GeneratedTimberStandComposition::NorthDominant => {
            u8::from(!candidate_is_north)
        }
        super::super::layout::GeneratedTimberStandComposition::SouthDominant => {
            u8::from(candidate_is_north)
        }
    }
}

pub fn run_resource_stage(input: ResourcesStageInput<'_>) -> ResourcesStageOutput {
    let planned_groups = planned_resource_node_groups(input);
    let forest_stands = planned_forest_stands(input);
    let diagnostics = planned_groups
        .iter()
        .flat_map(resource_group_diagnostics)
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let mut occupied_positions = HashSet::new();

    ResourcesStageOutput {
        resource_nodes: planned_groups
            .into_iter()
            .flat_map(|group| {
                let GeneratedResourceNodeGroup {
                    node_id,
                    positions,
                    amount_per_node,
                    ..
                } = group;
                positions.into_vec().into_iter().map(move |position| {
                    OwnedResourceNodeSpec::new(node_id.as_ref(), position)
                        .with_amount(amount_per_node)
                })
            })
            .filter(|node| occupied_positions.insert(node.position))
            .collect(),
        forest_stands,
        diagnostics,
    }
}

fn planned_forest_stands(input: ResourcesStageInput<'_>) -> Vec<GeneratedForestStandPlan> {
    input
        .macro_layout
        .timber_stand_areas()
        .map(|area| GeneratedForestStandPlan {
            area,
            node_id: input.ecology_pacing.forest_stand.node_id.clone(),
            amount_per_node: input.ecology_pacing.forest_stand.initial_amount_per_node,
            recovery: input.ecology_pacing.forest_stand.recovery.clone(),
        })
        .collect()
}

fn resource_group_diagnostics(group: &GeneratedResourceNodeGroup) -> Vec<Box<str>> {
    if let Some(label) = world_scale_front_label(group.kind) {
        return vec![
            format!("{label}: {}", format_positions(group.positions.as_ref())).into_boxed_str(),
        ];
    }
    if group.material_expeditions.is_empty() {
        return Vec::new();
    }

    let expedition_summary = group
        .material_expeditions
        .iter()
        .map(|expedition| {
            format!(
                "{}={}",
                expedition.phase,
                format_positions(expedition.positions.as_ref())
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    vec![format!("{:?} expeditions: {expedition_summary}", group.kind).into_boxed_str()]
}

fn format_positions(positions: &[GridPosition]) -> String {
    positions
        .iter()
        .map(|position| format!("({}, {})", position.0.x, position.0.y))
        .collect::<Vec<_>>()
        .join(", ")
}

fn generate_material_expedition_positions(
    band: &crate::gameplay::world::bootstrap::landscape_archetypes::ProceduralResourceBand,
    policy: crate::gameplay::world::bootstrap::landscape_archetypes::ProceduralMaterialExpeditionPolicy,
    macro_layout: &GeneratedMacroLayout,
    stage_seed: u64,
    settlement_position: GridPosition,
) -> PlannedBandPlacement {
    let candidates = band.generated_positions(macro_layout).into_vec();
    let primary_positions = select_material_expedition_positions(
        candidates.clone(),
        policy.primary_destination_count(),
        settlement_position,
        mix_seed(stage_seed, 0x210),
        false,
        "primary material destinations",
        &[],
    );
    let follow_up_positions = select_material_expedition_positions(
        candidates,
        policy.follow_up_destination_count(),
        settlement_position,
        mix_seed(stage_seed, 0x220),
        true,
        "follow-up material destinations",
        primary_positions.as_ref(),
    );

    let mut positions = primary_positions
        .iter()
        .chain(follow_up_positions.iter())
        .copied()
        .collect::<Vec<_>>();
    positions.sort_unstable_by_key(|position| (position.0.y, position.0.x));

    PlannedBandPlacement {
        positions: positions.into_boxed_slice(),
        material_expeditions: Box::from([
            GeneratedMaterialExpedition {
                phase: GeneratedMaterialExpeditionPhase::Primary,
                positions: primary_positions,
            },
            GeneratedMaterialExpedition {
                phase: GeneratedMaterialExpeditionPhase::FollowUp,
                positions: follow_up_positions,
            },
        ]),
    }
}

fn select_material_expedition_positions(
    mut candidates: Vec<GridPosition>,
    desired_count: usize,
    settlement_position: GridPosition,
    seed: u64,
    prefer_farther: bool,
    label: &str,
    excluded_positions: &[GridPosition],
) -> Box<[GridPosition]> {
    candidates.retain(|position| !excluded_positions.contains(position));
    candidates.sort_unstable_by_key(|position| {
        let distance = settlement_position.manhattan_distance(*position);
        (
            if prefer_farther {
                u32::MAX.saturating_sub(distance)
            } else {
                distance
            },
            seeded_position_hash(seed, *position),
            position.0.y,
            position.0.x,
        )
    });
    candidates.truncate(desired_count);
    assert!(
        candidates.len() == desired_count,
        "{label} should produce {desired_count} positions"
    );
    candidates.sort_unstable_by_key(|position| (position.0.y, position.0.x));
    candidates.into_boxed_slice()
}

fn generate_cluster_positions(
    kind: GeneratedResourceBandKind,
    policy: ProceduralFoodClusterPolicy,
    layout: &GeneratedMacroLayout,
    settlement_position: GridPosition,
    stage_seed: u64,
) -> Box<[GridPosition]> {
    let seed = mix_seed(stage_seed, kind_seed_offset(kind));
    let candidates = match kind {
        GeneratedResourceBandKind::NearbyBerries
        | GeneratedResourceBandKind::NearbyBarley
        | GeneratedResourceBandKind::FartherBerries
        | GeneratedResourceBandKind::FartherBarley
        | GeneratedResourceBandKind::FrontierBerries => {
            berry_cluster_candidates(kind, layout, settlement_position)
        }
        GeneratedResourceBandKind::FrontierBarley => {
            berry_cluster_candidates(kind, layout, settlement_position)
        }
        GeneratedResourceBandKind::NearbyFishing
        | GeneratedResourceBandKind::FartherFishing
        | GeneratedResourceBandKind::FrontierFishing => {
            fishing_cluster_candidates(kind, layout, settlement_position)
        }
        _ => panic!("only clustered bands should use cluster generation"),
    };

    let pool = match kind {
        GeneratedResourceBandKind::NearbyBerries | GeneratedResourceBandKind::NearbyBarley => {
            nearby_candidate_pool(
                &candidates,
                settlement_position,
                policy.cluster_count(),
                seed,
            )
        }
        GeneratedResourceBandKind::NearbyFishing => nearby_fishing_candidate_pool(
            &candidates,
            settlement_position,
            policy.cluster_count(),
            seed,
            layout,
        ),
        GeneratedResourceBandKind::FartherBerries
        | GeneratedResourceBandKind::FartherBarley
        | GeneratedResourceBandKind::FrontierBerries
        | GeneratedResourceBandKind::FrontierBarley => farther_candidate_pool(
            &candidates,
            settlement_position,
            policy.cluster_count(),
            seed,
        ),
        GeneratedResourceBandKind::FartherFishing | GeneratedResourceBandKind::FrontierFishing => {
            farther_fishing_candidate_pool(
                &candidates,
                settlement_position,
                policy.cluster_count(),
                seed,
                layout,
            )
        }
        _ => unreachable!(),
    };
    let focus = pool.first().copied().unwrap_or_else(|| {
        panic!(
            "cluster generation should keep at least one candidate for {:?} from {} topology candidates",
            kind,
            candidates.len()
        )
    });

    select_cluster_positions(&pool, focus, policy, seed)
}

fn berry_cluster_candidates(
    kind: GeneratedResourceBandKind,
    layout: &GeneratedMacroLayout,
    settlement_position: GridPosition,
) -> Vec<GridPosition> {
    let mut candidates = Vec::new();
    let siting_anchor = layout
        .nearest_topology_anchor_of_kind(
            super::super::layout::GeneratedTopologyAnchorKind::StarterSitingCandidate,
            settlement_position,
        )
        .map(|anchor| anchor.position);
    let corridor_anchors = layout
        .corridor_approach_anchors()
        .map(|anchor| anchor.position)
        .collect::<Vec<_>>();
    let landmark_anchors = layout
        .landmark_pull_anchors()
        .map(|anchor| anchor.position)
        .collect::<Vec<_>>();
    let band_anchors = layout
        .resource_band(kind)
        .map(|band| band.positions.as_ref())
        .unwrap_or(&[]);

    for &band_anchor in band_anchors {
        candidates.extend(anchor_neighborhood(band_anchor, 2));
        let corridor_anchor = if matches!(
            kind,
            GeneratedResourceBandKind::FrontierBerries | GeneratedResourceBandKind::FrontierBarley
        ) {
            nearest_position(
                band_anchor,
                layout
                    .region_corridor_chokepoint_anchors()
                    .map(|anchor| anchor.position),
            )
            .or_else(|| nearest_position(band_anchor, corridor_anchors.iter().copied()))
        } else {
            nearest_position(band_anchor, corridor_anchors.iter().copied())
        };
        if let Some(corridor_anchor) = corridor_anchor {
            candidates.extend(anchor_neighborhood(corridor_anchor, 1));
            candidates.extend(clearing_transition_cells(
                layout.starter_clearing,
                corridor_anchor,
                3,
                2,
            ));
        }
        if let Some(siting_anchor) = siting_anchor {
            candidates.extend(clearing_transition_cells(
                layout.starter_clearing,
                siting_anchor,
                2,
                2,
            ));
        }
        if matches!(
            kind,
            GeneratedResourceBandKind::FartherBerries
                | GeneratedResourceBandKind::FartherBarley
                | GeneratedResourceBandKind::FrontierBerries
                | GeneratedResourceBandKind::FrontierBarley
        ) && let Some(landmark_anchor) =
            nearest_position(band_anchor, landmark_anchors.iter().copied())
        {
            candidates.extend(anchor_neighborhood(landmark_anchor, 2));
        }
    }

    let normalized = normalize_topology_candidates(candidates, layout, true, false);
    if normalized.is_empty() {
        return band_anchors
            .iter()
            .copied()
            .filter(|position| in_bounds(layout.map_dimensions, *position))
            .filter(|position| !layout.starter_clearing.contains(*position))
            .filter(|position| {
                !layout
                    .stone_ridge_regions()
                    .any(|stone_region| stone_region.contains(*position))
            })
            .collect();
    }
    normalized
}

fn fishing_cluster_candidates(
    kind: GeneratedResourceBandKind,
    layout: &GeneratedMacroLayout,
    settlement_position: GridPosition,
) -> Vec<GridPosition> {
    let shoreline_focuses = layout
        .topology_anchors
        .iter()
        .filter(|anchor| {
            matches!(
                anchor.kind,
                super::super::layout::GeneratedTopologyAnchorKind::ShorelineFocus
                    | super::super::layout::GeneratedTopologyAnchorKind::WaterAccessLane
            )
        })
        .map(|anchor| anchor.position)
        .collect::<Vec<_>>();
    let band_anchors = layout
        .resource_band(kind)
        .map(|band| band.positions.as_ref())
        .unwrap_or(&[]);
    let mut candidates = band_anchors
        .iter()
        .copied()
        .flat_map(|band_anchor| {
            let shoreline_focus = nearest_position(band_anchor, shoreline_focuses.iter().copied())
                .unwrap_or(band_anchor);
            shoreline_cells_for_focus(layout, shoreline_focus, settlement_position)
        })
        .collect::<Vec<_>>();
    if candidates.len() < 4 {
        if kind == GeneratedResourceBandKind::FrontierFishing && !band_anchors.is_empty() {
            candidates.extend(
                band_anchors
                    .iter()
                    .copied()
                    .filter_map(|band_anchor| {
                        layout.watercourse.footprints().min_by_key(|region| {
                            rect_center_cell(*region).manhattan_distance(band_anchor)
                        })
                    })
                    .flat_map(|region| region.iter_cells()),
            );
        } else {
            candidates.extend(
                layout
                    .watercourse
                    .footprints()
                    .flat_map(|region| region.iter_cells()),
            );
        }
    }

    let normalized = normalize_topology_candidates(candidates, layout, false, true);
    if normalized.is_empty() {
        return band_anchors
            .iter()
            .copied()
            .filter(|position| in_bounds(layout.map_dimensions, *position))
            .collect();
    }
    normalized
}

fn anchor_neighborhood(anchor: GridPosition, radius: u32) -> Vec<GridPosition> {
    let radius = i32::try_from(radius).unwrap_or_default();
    let mut cells = Vec::new();
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let position = GridPosition::new(anchor.0.x + dx, anchor.0.y + dy);
            if anchor.manhattan_distance(position) <= u32::try_from(radius).unwrap_or_default() + 1
            {
                cells.push(position);
            }
        }
    }
    cells
}

fn nearest_position(
    reference: GridPosition,
    positions: impl Iterator<Item = GridPosition>,
) -> Option<GridPosition> {
    positions.min_by_key(|position| position.manhattan_distance(reference))
}

fn nearby_candidate_pool(
    candidates: &[GridPosition],
    settlement_position: GridPosition,
    cluster_count: usize,
    seed: u64,
) -> Vec<GridPosition> {
    let mut sorted = candidates.to_vec();
    sorted.sort_unstable_by_key(|position| {
        (
            settlement_position.manhattan_distance(*position),
            seeded_position_hash(seed, *position),
            position.0.y,
            position.0.x,
        )
    });
    let pool_len = sorted
        .len()
        .min(cluster_count.saturating_mul(4).max(cluster_count));
    sorted.truncate(pool_len);
    sorted
}

fn farther_candidate_pool(
    candidates: &[GridPosition],
    settlement_position: GridPosition,
    cluster_count: usize,
    seed: u64,
) -> Vec<GridPosition> {
    let mut sorted = candidates.to_vec();
    sorted.sort_unstable_by_key(|position| {
        (
            Reverse(settlement_position.manhattan_distance(*position)),
            seeded_position_hash(seed, *position),
            position.0.y,
            position.0.x,
        )
    });
    let pool_len = sorted
        .len()
        .min(cluster_count.saturating_mul(4).max(cluster_count));
    sorted.truncate(pool_len);
    sorted
}

fn nearby_fishing_candidate_pool(
    candidates: &[GridPosition],
    settlement_position: GridPosition,
    cluster_count: usize,
    seed: u64,
    layout: &GeneratedMacroLayout,
) -> Vec<GridPosition> {
    let mut sorted = candidates.to_vec();
    sorted.sort_unstable_by_key(|position| {
        (
            settlement_position.manhattan_distance(*position),
            Reverse(fishing_shore_access_score(layout, *position)),
            seeded_position_hash(seed, *position),
            position.0.y,
            position.0.x,
        )
    });
    let pool_len = sorted
        .len()
        .min(cluster_count.saturating_mul(4).max(cluster_count));
    sorted.truncate(pool_len);
    sorted
}

fn farther_fishing_candidate_pool(
    candidates: &[GridPosition],
    settlement_position: GridPosition,
    cluster_count: usize,
    seed: u64,
    layout: &GeneratedMacroLayout,
) -> Vec<GridPosition> {
    let mut sorted = candidates.to_vec();
    sorted.sort_unstable_by_key(|position| {
        (
            Reverse(settlement_position.manhattan_distance(*position)),
            Reverse(fishing_shore_access_score(layout, *position)),
            seeded_position_hash(seed, *position),
            position.0.y,
            position.0.x,
        )
    });
    let pool_len = sorted
        .len()
        .min(cluster_count.saturating_mul(4).max(cluster_count));
    sorted.truncate(pool_len);
    sorted
}

fn select_cluster_positions(
    candidates: &[GridPosition],
    focus: GridPosition,
    policy: ProceduralFoodClusterPolicy,
    seed: u64,
) -> Box<[GridPosition]> {
    let cluster_count = policy.cluster_count();
    let minimum_accessible = policy.minimum_accessible_nodes();
    let mut ranked = candidates.to_vec();
    ranked.sort_unstable_by_key(|position| {
        (
            focus.manhattan_distance(*position),
            seeded_position_hash(seed, *position),
            position.0.y,
            position.0.x,
        )
    });

    let mut selected = Vec::<GridPosition>::new();
    for position in ranked.iter().copied() {
        let required_separation = if selected.len() < minimum_accessible {
            policy.spread
        } else {
            policy.spread.saturating_sub(1).max(1)
        };
        if selected
            .iter()
            .all(|existing| existing.manhattan_distance(position) >= required_separation)
        {
            selected.push(position);
            if selected.len() == cluster_count {
                break;
            }
        }
    }

    if selected.len() < cluster_count {
        for position in ranked {
            if !selected.contains(&position) {
                selected.push(position);
                if selected.len() == cluster_count {
                    break;
                }
            }
        }
    }

    assert!(
        selected.len() == cluster_count,
        "cluster generation should produce {} positions from {} candidates",
        cluster_count,
        candidates.len()
    );
    assert!(
        selected.len() >= minimum_accessible,
        "cluster generation should preserve at least {} accessible positions",
        minimum_accessible
    );

    selected.sort_unstable_by_key(|position| (position.0.y, position.0.x));
    selected.into_boxed_slice()
}

fn normalize_topology_candidates(
    candidates: Vec<GridPosition>,
    layout: &GeneratedMacroLayout,
    exclude_clearing: bool,
    allow_water: bool,
) -> Vec<GridPosition> {
    let mut normalized = candidates
        .into_iter()
        .filter(|position| in_bounds(layout.map_dimensions, *position))
        .filter(|position| {
            allow_water
                || !layout
                    .water_regions()
                    .any(|water_region| water_region.contains(*position))
        })
        .filter(|position| {
            !layout
                .stone_ridge_regions()
                .any(|stone_region| stone_region.contains(*position))
        })
        .filter(|position| {
            !layout
                .timber_stand_areas()
                .any(|timber_stand| timber_stand.contains(*position))
        })
        .filter(|position| !exclude_clearing || !layout.starter_clearing.contains(*position))
        .collect::<Vec<_>>();
    normalized.sort_unstable_by_key(|position| (position.0.y, position.0.x));
    normalized.dedup();
    normalized
}

fn clearing_transition_cells(
    clearing: GridRect,
    target: GridPosition,
    outward_depth: u32,
    lateral_radius: u32,
) -> Vec<GridPosition> {
    let center = rect_center_cell(clearing);
    let dx = target.0.x - center.0.x;
    let dy = target.0.y - center.0.y;
    let lateral_radius = i32::try_from(lateral_radius).unwrap_or_default();
    let outward_depth = i32::try_from(outward_depth).unwrap_or_default();
    let mut candidates = Vec::new();

    if dx.abs() >= dy.abs() {
        let edge_x = if dx >= 0 {
            clearing.max_exclusive().x
        } else {
            clearing.min.x - 1
        };
        let step_x = if dx >= 0 { 1 } else { -1 };
        let anchor_y = target
            .0
            .y
            .clamp(clearing.min.y, clearing.max_exclusive().y - 1);
        for depth in 0..outward_depth {
            let x = edge_x + step_x * depth;
            for offset in -lateral_radius..=lateral_radius {
                candidates.push(GridPosition::new(x, anchor_y + offset));
            }
        }
    } else {
        let edge_y = if dy >= 0 {
            clearing.max_exclusive().y
        } else {
            clearing.min.y - 1
        };
        let step_y = if dy >= 0 { 1 } else { -1 };
        let anchor_x = target
            .0
            .x
            .clamp(clearing.min.x, clearing.max_exclusive().x - 1);
        for depth in 0..outward_depth {
            let y = edge_y + step_y * depth;
            for offset in -lateral_radius..=lateral_radius {
                candidates.push(GridPosition::new(anchor_x + offset, y));
            }
        }
    }

    candidates
}

fn shoreline_cells_for_region(rect: GridRect, reference: GridPosition) -> Vec<GridPosition> {
    let shoreline_x = if rect_center_cell(rect).0.x <= reference.0.x {
        rect.max_exclusive().x - 1
    } else {
        rect.min.x
    };
    (rect.min.y..rect.max_exclusive().y)
        .map(|y| GridPosition::new(shoreline_x, y))
        .collect()
}

fn shoreline_cells_for_focus(
    layout: &GeneratedMacroLayout,
    focus: GridPosition,
    settlement_position: GridPosition,
) -> Vec<GridPosition> {
    let region = water_region_for_focus(layout, focus);
    let mut shoreline = shoreline_cells_for_region(region, settlement_position);
    shoreline.retain(|position| position.manhattan_distance(focus) <= 8);
    if shoreline.len() < 2 {
        shoreline_cells_for_region(region, settlement_position)
    } else {
        shoreline
    }
}

fn water_region_for_focus(layout: &GeneratedMacroLayout, focus: GridPosition) -> GridRect {
    layout
        .water_regions()
        .min_by_key(|region| {
            if region.contains(focus) {
                0
            } else {
                rect_center_cell(*region).manhattan_distance(focus)
            }
        })
        .expect("generated layouts should always retain at least one water region")
}

fn fishing_shore_access_score(layout: &GeneratedMacroLayout, position: GridPosition) -> u8 {
    (-1..=1)
        .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
        .filter(|(dx, dy)| !(*dx == 0 && *dy == 0))
        .map(|(dx, dy)| GridPosition::new(position.0.x + dx, position.0.y + dy))
        .filter(|candidate| in_bounds(layout.map_dimensions, *candidate))
        .filter(|candidate| {
            !layout
                .water_regions()
                .any(|water_region| water_region.contains(*candidate))
        })
        .count()
        .min(usize::from(u8::MAX)) as u8
}

fn in_bounds(dimensions: crate::gameplay::world::MapDimensions, position: GridPosition) -> bool {
    position.0.x >= 0
        && position.0.y >= 0
        && position.0.x < i32::try_from(dimensions.cells.x).unwrap_or_default()
        && position.0.y < i32::try_from(dimensions.cells.y).unwrap_or_default()
}

fn kind_seed_offset(kind: GeneratedResourceBandKind) -> u64 {
    match kind {
        GeneratedResourceBandKind::NearbyBerries => 0x10,
        GeneratedResourceBandKind::NearbyBarley => 0x18,
        GeneratedResourceBandKind::NearbyFishing => 0x20,
        GeneratedResourceBandKind::FartherBerries => 0x30,
        GeneratedResourceBandKind::FartherBarley => 0x38,
        GeneratedResourceBandKind::FartherFishing => 0x40,
        GeneratedResourceBandKind::FrontierBerries => 0x50,
        GeneratedResourceBandKind::FrontierBarley => 0x58,
        GeneratedResourceBandKind::FrontierFishing => 0x60,
        _ => 0,
    }
}

fn world_scale_front_label(kind: GeneratedResourceBandKind) -> Option<&'static str> {
    match kind {
        GeneratedResourceBandKind::FrontierFallenTimber => Some("frontier_timber_front"),
        GeneratedResourceBandKind::FrontierBerries => Some("frontier_forage_front"),
        GeneratedResourceBandKind::FrontierBarley => Some("frontier_barley_front"),
        GeneratedResourceBandKind::FrontierFishing => Some("frontier_fishing_front"),
        _ => None,
    }
}

fn mix_seed(seed: u64, salt: u64) -> u64 {
    splitmix64(seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

fn seeded_position_hash(seed: u64, position: GridPosition) -> u64 {
    splitmix64(
        seed ^ ((position.0.x as i64 as u64) << 32)
            ^ (position.0.y as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15),
    )
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::world::SpawnRegionRegistry;
    use crate::gameplay::world::bootstrap::layout::GeneratedResourceBandKind;
    use crate::gameplay::world::bootstrap::preset_ids;
    use crate::gameplay::world::bootstrap::provenance::ProceduralGenerationStage;

    fn resource_stage_output_for_seed(seed: u64) -> ResourcesStageOutput {
        resource_stage_output_for_preset_seed(preset_ids::BOUNDED_V1, seed)
    }

    fn resource_stage_output_for_preset_seed(preset_id: &str, seed: u64) -> ResourcesStageOutput {
        run_resource_stage_for_preset_seed(preset_id, seed).0
    }

    fn planned_resource_groups_for_preset_seed(
        preset_id: &str,
        seed: u64,
    ) -> (GeneratedMacroLayout, Vec<GeneratedResourceNodeGroup>) {
        let (output, macro_layout, _, planned_groups) =
            run_resource_stage_for_preset_seed(preset_id, seed);
        let _ = output;
        (macro_layout, planned_groups)
    }

    fn run_resource_stage_for_preset_seed(
        preset_id: &str,
        seed: u64,
    ) -> (
        ResourcesStageOutput,
        GeneratedMacroLayout,
        crate::gameplay::world::bootstrap::generated::siting::SitingStageOutput,
        Vec<GeneratedResourceNodeGroup>,
    ) {
        run_resource_stage_for_preset_attempt(preset_id, seed, 0)
    }

    fn run_resource_stage_for_preset_attempt(
        preset_id: &str,
        seed: u64,
        attempt_index: u16,
    ) -> (
        ResourcesStageOutput,
        GeneratedMacroLayout,
        crate::gameplay::world::bootstrap::generated::siting::SitingStageOutput,
        Vec<GeneratedResourceNodeGroup>,
    ) {
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_id)
            .unwrap_or_else(|| panic!("preset `{preset_id}` should exist"));
        let provenance = preset
            .generation_provenance(seed, attempt_index)
            .expect("resource stage test should derive provenance");
        let macro_layout = super::super::topology::run_topology_stage(
            super::super::topology::TopologyStageInput {
                preset,
                requested_seed: provenance.request.requested_seed(),
                attempt_index: provenance.attempt_index,
                stage_seed: provenance
                    .stream_seed(ProceduralGenerationStage::Topology)
                    .expect("topology stream seed should exist"),
                terrain_registry: crate::gameplay::world::TerrainRegistry::shared(),
            },
        )
        .macro_layout;
        let siting =
            super::super::siting::run_siting_stage(super::super::siting::SitingStageInput {
                preset,
                start_policy: preset.start_policy(),
                requested_seed: provenance.request.requested_seed(),
                attempt_index: provenance.attempt_index,
                macro_layout: &macro_layout,
                stage_seed: provenance
                    .stream_seed(ProceduralGenerationStage::Siting)
                    .expect("siting stream seed should exist"),
                spawn_region_registry: SpawnRegionRegistry::shared(),
                scenario_path: "resource-stage-test",
            })
            .expect("siting should succeed for resource stage test");
        let input = ResourcesStageInput {
            ecology_pacing: preset.resolved_ecology_pacing_bundle(
                provenance.request.requested_seed(),
                provenance.attempt_index,
            ),
            macro_layout: &macro_layout,
            stage_seed: provenance
                .stream_seed(ProceduralGenerationStage::Resources)
                .expect("resource stream seed should exist"),
            settlement_position: siting.settlement_position,
        };
        let planned_groups = planned_resource_node_groups(input);
        let output = run_resource_stage(input);
        (output, macro_layout, siting, planned_groups)
    }

    #[test]
    fn resources_stage_expands_generated_resource_bands_into_nodes() {
        let output = resource_stage_output_for_seed(42);

        assert_eq!(output.resource_nodes.len(), 28);
        assert_eq!(
            output
                .resource_nodes
                .iter()
                .filter(|node| node.node_id.as_ref() == "stick_scrub")
                .count(),
            2
        );
        assert_eq!(
            output
                .resource_nodes
                .iter()
                .filter(|node| node.node_id.as_ref() == "fallen_timber")
                .count(),
            3
        );
        assert_eq!(
            output
                .resource_nodes
                .iter()
                .filter(|node| node.node_id.as_ref() == "berry_bush")
                .count(),
            7
        );
        assert_eq!(
            output
                .resource_nodes
                .iter()
                .filter(|node| node.node_id.as_ref() == "wild_barley_patch")
                .count(),
            7
        );
        assert_eq!(
            output
                .resource_nodes
                .iter()
                .filter(|node| node.node_id.as_ref() == "fishing_spot")
                .count(),
            7
        );
        assert_eq!(
            output
                .resource_nodes
                .iter()
                .filter(|node| node.node_id.as_ref() == "stone_outcrop_harvest")
                .count(),
            2
        );
        assert_eq!(output.diagnostics.len(), 5);
        assert!(
            output
                .diagnostics
                .iter()
                .any(|entry| entry.contains("follow_up"))
        );
        assert!(
            output
                .diagnostics
                .iter()
                .any(|entry| entry.contains("frontier_timber_front"))
        );
        assert!(
            output
                .diagnostics
                .iter()
                .any(|entry| entry.contains("frontier_forage_front"))
        );
        assert!(
            output
                .diagnostics
                .iter()
                .any(|entry| entry.contains("frontier_barley_front"))
        );
        assert!(
            output
                .diagnostics
                .iter()
                .any(|entry| entry.contains("frontier_fishing_front"))
        );
    }

    #[test]
    fn resources_stage_carries_forest_recovery_metadata_into_stand_plans() {
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let landscape_profile = preset.resolved_landscape_profile(42, 0);
        let ecology_pacing = &landscape_profile.ecology_pacing_bundle;
        let (output, macro_layout, _, _) =
            run_resource_stage_for_preset_seed(preset_ids::BOUNDED_V1, 42);

        assert_eq!(
            output
                .forest_stands
                .iter()
                .map(|stand| stand.area)
                .collect::<Vec<_>>(),
            macro_layout.timber_stand_areas().collect::<Vec<_>>()
        );
        assert!(
            output
                .forest_stands
                .iter()
                .all(|stand| stand.node_id == ecology_pacing.forest_stand.node_id)
        );
        assert!(output.forest_stands.iter().all(|stand| {
            stand.amount_per_node == ecology_pacing.forest_stand.initial_amount_per_node
        }));
        assert!(
            output
                .forest_stands
                .iter()
                .all(|stand| { stand.recovery == ecology_pacing.forest_stand.recovery })
        );
    }

    #[test]
    fn resources_stage_varies_clustered_resource_positions_by_seed() {
        let first = resource_stage_output_for_seed(42);
        let second = resource_stage_output_for_seed(43);

        let first_clusters = first
            .resource_nodes
            .iter()
            .filter(|node| {
                matches!(
                    node.node_id.as_ref(),
                    "berry_bush" | "wild_barley_patch" | "fishing_spot"
                )
            })
            .map(|node| (node.node_id.as_ref().to_string(), node.position))
            .collect::<Vec<_>>();
        let second_clusters = second
            .resource_nodes
            .iter()
            .filter(|node| {
                matches!(
                    node.node_id.as_ref(),
                    "berry_bush" | "wild_barley_patch" | "fishing_spot"
                )
            })
            .map(|node| (node.node_id.as_ref().to_string(), node.position))
            .collect::<Vec<_>>();

        assert_ne!(first_clusters, second_clusters);
    }

    #[test]
    fn resources_stage_varies_wood_zones_by_seed() {
        let first = resource_stage_output_for_seed(42);
        let second = resource_stage_output_for_seed(43);

        let first_wood = first
            .resource_nodes
            .iter()
            .filter(|node| matches!(node.node_id.as_ref(), "stick_scrub" | "fallen_timber"))
            .map(|node| (node.node_id.as_ref().to_string(), node.position))
            .collect::<Vec<_>>();
        let second_wood = second
            .resource_nodes
            .iter()
            .filter(|node| matches!(node.node_id.as_ref(), "stick_scrub" | "fallen_timber"))
            .map(|node| (node.node_id.as_ref().to_string(), node.position))
            .collect::<Vec<_>>();

        assert_ne!(first_wood, second_wood);
    }

    #[test]
    fn resources_stage_adds_follow_up_material_expedition_nodes() {
        let (_, macro_layout, _, planned_groups) =
            run_resource_stage_for_preset_seed(preset_ids::BOUNDED_V1, 42);
        let stone_group = planned_groups
            .into_iter()
            .find(|group| group.kind == GeneratedResourceBandKind::FarStoneRidge)
            .expect("stone group should be planned");
        let stone_positions = macro_layout.stone_resource_positions().collect::<Vec<_>>();
        let primary = stone_group
            .material_expeditions
            .iter()
            .find(|expedition| expedition.phase == GeneratedMaterialExpeditionPhase::Primary)
            .expect("stone group should expose a primary expedition");
        let follow_up = stone_group
            .material_expeditions
            .iter()
            .find(|expedition| expedition.phase == GeneratedMaterialExpeditionPhase::FollowUp)
            .expect("stone group should expose a follow-up expedition");

        assert_eq!(primary.positions.len(), 1);
        assert_eq!(follow_up.positions.len(), 1);
        assert_ne!(primary.positions[0], follow_up.positions[0]);
        assert!(stone_positions.contains(&primary.positions[0]));
        assert!(stone_positions.contains(&follow_up.positions[0]));
    }

    #[test]
    fn resources_stage_keeps_nearby_barley_closer_than_farther_barley() {
        let (_, _, siting, planned_groups) =
            run_resource_stage_for_preset_seed(preset_ids::BOUNDED_V1, 42);
        let settlement_position = siting.settlement_position;
        let nearby = planned_groups
            .iter()
            .find(|group| group.kind == GeneratedResourceBandKind::NearbyBarley)
            .expect("nearby barley group should be planned");
        let farther = planned_groups
            .iter()
            .find(|group| group.kind == GeneratedResourceBandKind::FartherBarley)
            .expect("farther barley group should be planned");

        let nearby_distance = nearby
            .positions
            .iter()
            .map(|position| settlement_position.manhattan_distance(*position))
            .min()
            .expect("nearby barley should keep at least one position");
        let farther_distance = farther
            .positions
            .iter()
            .map(|position| settlement_position.manhattan_distance(*position))
            .min()
            .expect("farther barley should keep at least one position");

        assert!(nearby_distance < farther_distance);
    }

    #[test]
    fn resources_stage_food_clusters_follow_topology_anchor_windows() {
        let (_, macro_layout, _, planned_groups) =
            run_resource_stage_for_preset_seed(preset_ids::BOUNDED_V1, 42);
        let shoreline_focuses = macro_layout
            .topology_anchors
            .iter()
            .filter(|anchor| {
                matches!(
                    anchor.kind,
                    crate::gameplay::world::bootstrap::layout::GeneratedTopologyAnchorKind::ShorelineFocus
                        | crate::gameplay::world::bootstrap::layout::GeneratedTopologyAnchorKind::WaterAccessLane
                )
            })
            .map(|anchor| anchor.position)
            .collect::<Vec<_>>();
        let corridor_anchors = macro_layout
            .corridor_approach_anchors()
            .map(|anchor| anchor.position)
            .collect::<Vec<_>>();
        let frontier_anchors = macro_layout
            .frontier_band_focus_anchors()
            .map(|anchor| anchor.position)
            .collect::<Vec<_>>();
        let landmark_anchors = macro_layout
            .landmark_pull_anchors()
            .map(|anchor| anchor.position)
            .collect::<Vec<_>>();
        let siting_anchors = macro_layout
            .starter_siting_candidate_anchors()
            .map(|anchor| anchor.position)
            .collect::<Vec<_>>();

        for group in planned_groups.into_iter().filter(|group| {
            matches!(
                group.kind,
                GeneratedResourceBandKind::NearbyBerries
                    | GeneratedResourceBandKind::NearbyBarley
                    | GeneratedResourceBandKind::FartherBerries
                    | GeneratedResourceBandKind::FartherBarley
                    | GeneratedResourceBandKind::FrontierBerries
                    | GeneratedResourceBandKind::FrontierBarley
                    | GeneratedResourceBandKind::NearbyFishing
                    | GeneratedResourceBandKind::FartherFishing
                    | GeneratedResourceBandKind::FrontierFishing
            )
        }) {
            let band_anchors = macro_layout
                .resource_band(group.kind)
                .map(|band| band.positions.iter().copied().collect::<Vec<_>>())
                .unwrap_or_default();
            let support_anchors = match group.kind {
                GeneratedResourceBandKind::NearbyBerries
                | GeneratedResourceBandKind::NearbyBarley => corridor_anchors
                    .iter()
                    .chain(siting_anchors.iter())
                    .copied()
                    .collect::<Vec<_>>(),
                GeneratedResourceBandKind::FartherBerries
                | GeneratedResourceBandKind::FartherBarley => corridor_anchors
                    .iter()
                    .chain(landmark_anchors.iter())
                    .copied()
                    .collect::<Vec<_>>(),
                GeneratedResourceBandKind::FrontierBerries
                | GeneratedResourceBandKind::FrontierBarley => frontier_anchors
                    .iter()
                    .chain(landmark_anchors.iter())
                    .copied()
                    .collect::<Vec<_>>(),
                GeneratedResourceBandKind::NearbyFishing
                | GeneratedResourceBandKind::FartherFishing
                | GeneratedResourceBandKind::FrontierFishing => shoreline_focuses.clone(),
                _ => unreachable!(),
            };
            if band_anchors.is_empty() && group.kind == GeneratedResourceBandKind::FrontierFishing {
                continue;
            }
            let all_anchors = band_anchors
                .iter()
                .chain(support_anchors.iter())
                .copied()
                .collect::<Vec<_>>();

            assert!(
                group.positions.iter().all(|position| {
                    all_anchors
                        .iter()
                        .any(|anchor| anchor.manhattan_distance(*position) <= 8)
                }),
                "{:?} positions {:?} drifted away from anchor windows {:?}",
                group.kind,
                group.positions,
                all_anchors
            );
        }
    }

    #[test]
    fn resources_stage_keeps_forager_shore_default_seed_positions_unique() {
        let seed = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::FORAGER_SHORE_V1)
            .expect("forager shore preset should exist")
            .default_seed();
        let (_, planned_groups) =
            planned_resource_groups_for_preset_seed(preset_ids::FORAGER_SHORE_V1, seed);
        let mut positions = planned_groups
            .into_iter()
            .flat_map(|group| {
                group
                    .positions
                    .iter()
                    .copied()
                    .map(move |position| (group.kind, position))
                    .collect::<Vec<_>>()
            })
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

        assert!(duplicates.is_empty(), "resource conflicts: {duplicates:?}");
    }

    #[test]
    fn resources_stage_keeps_retrying_forager_shore_positions_unique() {
        let (_, _, _, planned_groups) =
            run_resource_stage_for_preset_attempt(preset_ids::FORAGER_SHORE_V1, 42, 2);
        let mut positions = planned_groups
            .into_iter()
            .flat_map(|group| {
                group
                    .positions
                    .iter()
                    .copied()
                    .map(move |position| (group.kind, position))
                    .collect::<Vec<_>>()
            })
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

        assert!(duplicates.is_empty(), "resource conflicts: {duplicates:?}");
    }
}
