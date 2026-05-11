use super::super::layout::{
    FOREST_EDGE_WILDLIFE_HABITAT_FAMILY_ID, GeneratedBoundaryBarrierKind,
    GeneratedBoundaryBarrierLayout, GeneratedMacroLayout, GeneratedRegionCorridorKind,
    GeneratedRegionCorridorLayout, GeneratedResourceBandKind, GeneratedResourceBandLayout,
    GeneratedSpawnRegionLayout, GeneratedTopologyAnchorKind, GeneratedTopologyAnchorLayout,
    GeneratedTopologyRegionKind, GeneratedTopologyRegionLayout,
};
use super::super::owned::{
    OwnedTerrainFeatureResourceStandRecoverySpec, OwnedTerrainFeatureResourceStandSpec,
    OwnedTerrainFeatureSpec,
};
use super::super::presets::ProceduralStartPreset;
use super::super::provenance::{
    ProceduralBoundaryBarrierDetail, ProceduralLandmarkAnchorDetail,
    ProceduralLandmarkFamilyDetail, ProceduralLandmarkRegionDetail, ProceduralRegionCorridorDetail,
    ProceduralRegionGraphConnectionDetail, ProceduralRegionGraphDetail,
    ProceduralRegionGraphRegionDetail, ProceduralTopologyAnchorDetail, ProceduralTopologyDetail,
    ProceduralTopologyRegionDetail, ProvenanceGridPosition, ProvenanceGridRect,
};
use super::super::topology_bundles::ProceduralRegionGraphSkeleton;
use crate::gameplay::world::{GridPosition, GridRect, TerrainRegistry};

#[derive(Clone, Copy)]
pub struct TopologyStageInput<'a> {
    pub preset: &'a ProceduralStartPreset,
    pub requested_seed: u64,
    pub attempt_index: u16,
    pub stage_seed: u64,
    pub terrain_registry: &'a TerrainRegistry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopologyStageOutput {
    pub macro_layout: GeneratedMacroLayout,
    pub region_graph_skeleton: ProceduralRegionGraphSkeleton,
    pub terrain_features: Vec<OwnedTerrainFeatureSpec>,
    pub detail: ProceduralTopologyDetail,
}

pub fn run_topology_stage(input: TopologyStageInput<'_>) -> TopologyStageOutput {
    let landscape_profile = input
        .preset
        .resolved_landscape_profile(input.requested_seed, input.attempt_index);
    let mut macro_layout = input.preset.generate_macro_layout(
        input.requested_seed,
        input.attempt_index,
        input.stage_seed,
    );
    let region_graph_skeleton = landscape_profile
        .topology_bundle
        .region_graph_skeleton(macro_layout.map_dimensions, input.stage_seed);
    augment_macro_layout_with_region_graph(&mut macro_layout, &region_graph_skeleton);
    let ecology_pacing = &landscape_profile.ecology_pacing_bundle;
    let detail = topology_detail(landscape_profile, &macro_layout, &region_graph_skeleton);
    let mut terrain_features = macro_layout
        .watercourse
        .regions
        .iter()
        .map(|region| {
            let terrain = input
                .terrain_registry
                .resolve(region.terrain_id.as_ref())
                .unwrap_or_else(|_| {
                    panic!(
                        "generated water region `{}` references unknown terrain `{}`",
                        region.name, region.terrain_id
                    )
                });
            OwnedTerrainFeatureSpec::new(region.name.as_ref(), terrain, region.footprint)
        })
        .collect::<Vec<_>>();
    terrain_features.extend(macro_layout.forest_masses.iter().map(|mass| {
        OwnedTerrainFeatureSpec::new(
            mass.name.as_ref(),
            input.terrain_registry.dense_forest(),
            mass.scenic_area,
        )
    }));
    terrain_features.extend(macro_layout.forest_masses.iter().filter_map(|mass| {
        mass.timber_stand_area.map(|timber_stand_area| {
            OwnedTerrainFeatureSpec::new(
                format!("{} Timber Stand", mass.name),
                input.terrain_registry.dense_forest(),
                timber_stand_area,
            )
            .with_resource_stand(
                OwnedTerrainFeatureResourceStandSpec::new(
                    ecology_pacing.forest_stand.node_id.as_ref(),
                    ecology_pacing.forest_stand.layout,
                    ecology_pacing.forest_stand.initial_amount_per_node,
                )
                .with_recovery(OwnedTerrainFeatureResourceStandRecoverySpec::new(
                    ecology_pacing
                        .forest_stand
                        .recovery
                        .stand_family_id
                        .as_ref(),
                    ecology_pacing
                        .forest_stand
                        .recovery
                        .target_density_per_100_cells,
                    ecology_pacing.forest_stand.recovery.regeneration_bias,
                )),
            )
        })
    }));
    terrain_features.extend(macro_layout.stone_landmark().regions.iter().map(|region| {
        let terrain = input
            .terrain_registry
            .resolve(region.terrain_id.as_ref())
            .unwrap_or_else(|_| {
                panic!(
                    "generated landmark region `{}` references unknown terrain `{}`",
                    region.name, region.terrain_id
                )
            });
        OwnedTerrainFeatureSpec::new(region.name.as_ref(), terrain, region.footprint)
    }));
    terrain_features.extend([
        OwnedTerrainFeatureSpec::new(
            "North Boundary",
            input.terrain_registry.boundary(),
            GridRect::new(
                0,
                0,
                macro_layout.map_dimensions.cells.x,
                landscape_profile.terrain.boundary_thickness,
            ),
        ),
        OwnedTerrainFeatureSpec::new(
            "South Boundary",
            input.terrain_registry.boundary(),
            GridRect::new(
                0,
                i32::try_from(
                    macro_layout
                        .map_dimensions
                        .cells
                        .y
                        .saturating_sub(landscape_profile.terrain.boundary_thickness),
                )
                .unwrap_or_default(),
                macro_layout.map_dimensions.cells.x,
                landscape_profile.terrain.boundary_thickness,
            ),
        ),
        OwnedTerrainFeatureSpec::new(
            "West Boundary",
            input.terrain_registry.boundary(),
            GridRect::new(
                0,
                0,
                landscape_profile.terrain.boundary_thickness,
                macro_layout.map_dimensions.cells.y,
            ),
        ),
        OwnedTerrainFeatureSpec::new(
            "East Boundary",
            input.terrain_registry.boundary(),
            GridRect::new(
                i32::try_from(
                    macro_layout
                        .map_dimensions
                        .cells
                        .x
                        .saturating_sub(landscape_profile.terrain.boundary_thickness),
                )
                .unwrap_or_default(),
                0,
                landscape_profile.terrain.boundary_thickness,
                macro_layout.map_dimensions.cells.y,
            ),
        ),
    ]);

    TopologyStageOutput {
        macro_layout,
        region_graph_skeleton,
        terrain_features,
        detail,
    }
}

fn topology_detail(
    landscape_profile: &super::super::presets::ProceduralStartPresetLandscapeProfile,
    macro_layout: &GeneratedMacroLayout,
    region_graph_skeleton: &ProceduralRegionGraphSkeleton,
) -> ProceduralTopologyDetail {
    let topology_bundle = &landscape_profile.topology_bundle;
    ProceduralTopologyDetail {
        landscape_archetype_id: landscape_profile.id.clone(),
        topology_bundle_id: topology_bundle.bundle_id.clone(),
        topology_bundle_source_id: topology_bundle.source_world_id.clone(),
        topology_bundle_source_label: topology_bundle.source_world_label.clone(),
        topology_bundle_policy_id: topology_bundle.synthesis_policy_id.clone(),
        topology_family_ids: topology_bundle.topology_family_ids(),
        watercourse_family_id: macro_layout.watercourse.family_id.clone(),
        watercourse_archetype_id: macro_layout.watercourse.archetype_id.clone(),
        starter_clearing_family_id: macro_layout.starter_clearing_family_id.clone(),
        starter_clearing_variant_id: macro_layout.starter_clearing_variant_id.clone(),
        opening_anchor_policy_id: topology_bundle.opening_anchor_policy_id.clone(),
        topology_selection_notes: topology_bundle.selection_notes.clone(),
        region_graph: ProceduralRegionGraphDetail {
            policy_id: region_graph_skeleton.policy_id.clone(),
            source_world_id: region_graph_skeleton.source_world_id.clone(),
            regions: region_graph_skeleton
                .regions
                .iter()
                .map(|region| ProceduralRegionGraphRegionDetail {
                    id: region.id.clone(),
                    name: region.name.clone(),
                    role: region.role.clone(),
                    scale_band: region.scale_band.clone(),
                    area: ProvenanceGridRect::from(region.area),
                    tags: region.tags.to_vec().into_boxed_slice(),
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
            connections: region_graph_skeleton
                .connections
                .iter()
                .map(|connection| ProceduralRegionGraphConnectionDetail {
                    from_region_id: connection.from_region_id.clone(),
                    to_region_id: connection.to_region_id.clone(),
                    intent: connection.intent.clone(),
                    tags: connection.tags.to_vec().into_boxed_slice(),
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        },
        anchors: macro_layout
            .topology_anchors
            .iter()
            .map(|anchor| ProceduralTopologyAnchorDetail {
                id: anchor.id.clone(),
                name: anchor.name.clone(),
                role: anchor.kind.to_string().into_boxed_str(),
                position: ProvenanceGridPosition::from(anchor.position),
                region_id: anchor.region_id.clone(),
                related_region_id: anchor.related_region_id.clone(),
                tags: anchor.tags.clone(),
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
        regions: macro_layout
            .topology_regions
            .iter()
            .map(|region| ProceduralTopologyRegionDetail {
                id: region.id.clone(),
                name: region.name.clone(),
                role: region.kind.to_string().into_boxed_str(),
                footprint: ProvenanceGridRect::from(region.area),
                region_id: region.region_id.clone(),
                tags: region.tags.clone(),
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
        region_corridors: macro_layout
            .region_corridors
            .iter()
            .map(|corridor| ProceduralRegionCorridorDetail {
                id: corridor.id.clone(),
                name: corridor.name.clone(),
                kind: corridor.kind.to_string().into_boxed_str(),
                from_region_id: corridor.from_region_id.clone(),
                to_region_id: corridor.to_region_id.clone(),
                footprint: ProvenanceGridRect::from(corridor.area),
                chokepoint: ProvenanceGridPosition::from(corridor.chokepoint),
                tags: corridor.tags.clone(),
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
        boundary_barriers: macro_layout
            .boundary_barriers
            .iter()
            .map(|barrier| ProceduralBoundaryBarrierDetail {
                id: barrier.id.clone(),
                name: barrier.name.clone(),
                kind: barrier.kind.to_string().into_boxed_str(),
                region_id: barrier.region_id.clone(),
                footprint: ProvenanceGridRect::from(barrier.area),
                tags: barrier.tags.clone(),
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
        traversal_corridor_family_id: landscape_profile
            .topology_bundle
            .traversal_corridor_family_id
            .clone(),
        landmark_families: macro_layout
            .mineral_landmarks
            .iter()
            .map(|family| ProceduralLandmarkFamilyDetail {
                family_id: family.family_id.clone(),
                archetype_id: family.archetype_id.clone(),
                name: family.name.clone(),
                regions: family
                    .regions
                    .iter()
                    .map(|region| ProceduralLandmarkRegionDetail {
                        name: region.name.clone(),
                        footprint: ProvenanceGridRect::from(region.footprint),
                    })
                    .collect::<Vec<_>>()
                    .into_boxed_slice(),
                anchors: family
                    .anchors
                    .iter()
                    .map(|anchor| ProceduralLandmarkAnchorDetail {
                        name: anchor.name.clone(),
                        role: landmark_anchor_role(anchor.kind).into(),
                        position: ProvenanceGridPosition::from(anchor.position),
                    })
                    .collect::<Vec<_>>()
                    .into_boxed_slice(),
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    }
}

fn augment_macro_layout_with_region_graph(
    macro_layout: &mut GeneratedMacroLayout,
    region_graph_skeleton: &ProceduralRegionGraphSkeleton,
) {
    annotate_existing_topology_surfaces(macro_layout, region_graph_skeleton);

    let shoreline_focuses = macro_layout
        .shoreline_focus_anchors()
        .cloned()
        .collect::<Vec<_>>();
    let starter_region = region_graph_skeleton
        .regions
        .iter()
        .find(|region| region.role.as_ref() == "starter_basin")
        .or_else(|| region_graph_skeleton.regions.first());
    let mut topology_regions = macro_layout.topology_regions.to_vec();
    let mut topology_anchors = macro_layout.topology_anchors.to_vec();
    let mut region_corridors = Vec::new();
    let mut boundary_barriers = Vec::new();
    let mut boundary_gates = Vec::new();
    let starter_region_id = starter_region.map(|region| region.id.clone());

    if let Some(starter_region) = starter_region {
        let protected_basin = inset_or_same(macro_layout.starter_clearing, 2, 2, 2, 2);
        topology_regions.push(
            GeneratedTopologyRegionLayout::new(
                format!("{} Protected Basin", starter_region.name),
                GeneratedTopologyRegionKind::ProtectedBasin,
                protected_basin,
            )
            .with_region(starter_region.id.clone())
            .with_tags(boxed_tags([
                "generated".to_string(),
                "protected_basin".to_string(),
                format!("region:{}", starter_region.id),
            ])),
        );
        topology_anchors.push(
            GeneratedTopologyAnchorLayout::new(
                format!("{} Protected Basin Focus", starter_region.name),
                GeneratedTopologyAnchorKind::ProtectedBasinFocus,
                rect_center(protected_basin),
            )
            .with_region(starter_region.id.clone())
            .with_tags(boxed_tags([
                "generated".to_string(),
                "protected_basin".to_string(),
                format!("region:{}", starter_region.id),
            ])),
        );
    }

    for shoreline in shoreline_focuses {
        if let Some(region) = region_for_position(region_graph_skeleton, shoreline.position) {
            let water_access_lane = water_access_lane_rect(macro_layout, shoreline.position);
            topology_regions.push(
                GeneratedTopologyRegionLayout::new(
                    format!("{} Lane", shoreline.name),
                    GeneratedTopologyRegionKind::WaterAccessLane,
                    water_access_lane,
                )
                .with_region(region.id.clone())
                .with_tags(boxed_tags([
                    "generated".to_string(),
                    "water_access_lane".to_string(),
                    format!("region:{}", region.id),
                ])),
            );
            topology_anchors.push(
                GeneratedTopologyAnchorLayout::new(
                    format!("{} Lane Focus", shoreline.name),
                    GeneratedTopologyAnchorKind::WaterAccessLane,
                    rect_center(water_access_lane),
                )
                .with_region(region.id.clone())
                .with_tags(boxed_tags([
                    "generated".to_string(),
                    "water_access_lane".to_string(),
                    format!("region:{}", region.id),
                ])),
            );
        }
    }

    for connection in region_graph_skeleton.connections.iter() {
        let Some(from_region) =
            region_by_id(region_graph_skeleton, connection.from_region_id.as_ref())
        else {
            continue;
        };
        let Some(to_region) = region_by_id(region_graph_skeleton, connection.to_region_id.as_ref())
        else {
            continue;
        };
        let (corridor_area, from_anchor, to_anchor, chokepoint) =
            region_connection_geometry(from_region.area, to_region.area);
        let kind = region_corridor_kind(connection.intent.as_ref());
        let corridor_name = format!(
            "{} to {} {}",
            from_region.name,
            to_region.name,
            corridor_kind_label(kind)
        );
        region_corridors.push(
            GeneratedRegionCorridorLayout::new(
                corridor_name.clone(),
                kind,
                from_region.id.clone(),
                to_region.id.clone(),
                corridor_area,
                chokepoint,
            )
            .with_tags(boxed_tags(
                connection.tags.iter().map(|tag| tag.to_string()).chain([
                    "generated".to_string(),
                    "region_graph_corridor".to_string(),
                    kind.to_string(),
                    format!("from:{}", from_region.id),
                    format!("to:{}", to_region.id),
                ]),
            )),
        );
        topology_anchors.push(
            GeneratedTopologyAnchorLayout::new(
                format!("{} Approach", corridor_name),
                GeneratedTopologyAnchorKind::RegionCorridorApproach,
                from_anchor,
            )
            .with_region(from_region.id.clone())
            .with_related_region(to_region.id.clone())
            .with_tags(boxed_tags([
                "generated".to_string(),
                "region_corridor".to_string(),
                kind.to_string(),
                format!("region:{}", from_region.id),
                format!("related_region:{}", to_region.id),
            ])),
        );
        topology_anchors.push(
            GeneratedTopologyAnchorLayout::new(
                format!("{} Chokepoint", corridor_name),
                GeneratedTopologyAnchorKind::RegionCorridorChokepoint,
                chokepoint,
            )
            .with_region(from_region.id.clone())
            .with_related_region(to_region.id.clone())
            .with_tags(boxed_tags([
                "generated".to_string(),
                "region_corridor".to_string(),
                "chokepoint".to_string(),
                kind.to_string(),
                format!("region:{}", from_region.id),
                format!("related_region:{}", to_region.id),
            ])),
        );
        let frontier_band = frontier_band_rect(to_region.area, corridor_area);
        topology_regions.push(
            GeneratedTopologyRegionLayout::new(
                format!("{} Frontier Band", to_region.name),
                GeneratedTopologyRegionKind::FrontierBand,
                frontier_band,
            )
            .with_region(to_region.id.clone())
            .with_tags(boxed_tags([
                "generated".to_string(),
                "frontier_band".to_string(),
                kind.to_string(),
                format!("region:{}", to_region.id),
                format!("related_region:{}", from_region.id),
            ])),
        );
        topology_anchors.push(
            GeneratedTopologyAnchorLayout::new(
                format!("{} Frontier Focus", corridor_name),
                GeneratedTopologyAnchorKind::FrontierBandFocus,
                rect_center(frontier_band),
            )
            .with_region(to_region.id.clone())
            .with_related_region(from_region.id.clone())
            .with_tags(boxed_tags([
                "generated".to_string(),
                "frontier_band".to_string(),
                kind.to_string(),
                format!("region:{}", to_region.id),
                format!("related_region:{}", from_region.id),
            ])),
        );
        if let Some((water_access_lane, water_access_anchor)) =
            frontier_water_access_lane(macro_layout, frontier_band, from_region, to_region)
        {
            topology_regions.push(water_access_lane);
            topology_anchors.push(water_access_anchor);
        }
        if kind == GeneratedRegionCorridorKind::BoundaryTransition {
            boundary_gates.push((to_region.id.clone(), to_anchor, from_region.id.clone()));
        }
    }

    for region in region_graph_skeleton.regions.iter().filter(|region| {
        region.role.as_ref() == "boundary" || region.scale_band.as_ref() == "world_edge"
    }) {
        let barrier_area = boundary_barrier_rect(region.area, macro_layout);
        boundary_barriers.push(
            GeneratedBoundaryBarrierLayout::new(
                format!("{} Boundary Barrier", region.name),
                GeneratedBoundaryBarrierKind::WorldEdge,
                region.id.clone(),
                barrier_area,
            )
            .with_tags(boxed_tags([
                "generated".to_string(),
                "boundary_barrier".to_string(),
                "world_edge".to_string(),
                format!("region:{}", region.id),
            ])),
        );
        topology_regions.push(
            GeneratedTopologyRegionLayout::new(
                format!("{} Boundary Barrier", region.name),
                GeneratedTopologyRegionKind::BoundaryBarrier,
                barrier_area,
            )
            .with_region(region.id.clone())
            .with_tags(boxed_tags([
                "generated".to_string(),
                "boundary_barrier".to_string(),
                format!("region:{}", region.id),
            ])),
        );
        let (gate_position, related_region_id) = boundary_gates
            .iter()
            .find(|(region_id, _, _)| region_id.as_ref() == region.id.as_ref())
            .map(|(_, position, related_region_id)| (*position, Some(related_region_id.clone())))
            .unwrap_or((rect_center(barrier_area), None));
        let mut gate = GeneratedTopologyAnchorLayout::new(
            format!("{} Boundary Gate", region.name),
            GeneratedTopologyAnchorKind::BoundaryGate,
            gate_position,
        )
        .with_region(region.id.clone())
        .with_tags(boxed_tags([
            "generated".to_string(),
            "boundary_gate".to_string(),
            format!("region:{}", region.id),
        ]));
        if let Some(related_region_id) = related_region_id {
            gate = gate.with_related_region(related_region_id);
        }
        topology_anchors.push(gate);
    }

    for anchor in topology_anchors
        .iter_mut()
        .filter(|anchor| anchor.kind == GeneratedTopologyAnchorKind::CorridorApproach)
    {
        if anchor.related_region_id.is_some() {
            continue;
        }
        let Some(region_id) = anchor.region_id.as_deref() else {
            continue;
        };
        let Some(corridor) = region_corridors
            .iter()
            .filter(|corridor| corridor.from_region_id.as_ref() == region_id)
            .min_by_key(|corridor| corridor.chokepoint.manhattan_distance(anchor.position))
        else {
            continue;
        };
        anchor.related_region_id = Some(corridor.to_region_id.clone());
        anchor.tags = merge_tags(
            anchor.tags.as_ref(),
            [
                "generated".to_string(),
                corridor.kind.to_string(),
                format!("region:{}", region_id),
                format!("related_region:{}", corridor.to_region_id),
            ],
        );
    }

    macro_layout.topology_regions = topology_regions.into_boxed_slice();
    macro_layout.topology_anchors = topology_anchors.into_boxed_slice();
    macro_layout.region_corridors = region_corridors.into_boxed_slice();
    macro_layout.boundary_barriers = boundary_barriers.into_boxed_slice();
    append_expansion_resource_bands(macro_layout, starter_region_id.as_deref());
    append_frontier_browse_habitats(macro_layout, starter_region_id.as_deref());
}

fn annotate_existing_topology_surfaces(
    macro_layout: &mut GeneratedMacroLayout,
    region_graph_skeleton: &ProceduralRegionGraphSkeleton,
) {
    for region in macro_layout.topology_regions.iter_mut() {
        region.region_id =
            region_for_rect(region_graph_skeleton, region.area).map(|region| region.id.clone());
        let mut extras = vec![
            "generated".to_string(),
            "topology_region".to_string(),
            region.kind.to_string(),
        ];
        if let Some(region_id) = region.region_id.as_deref() {
            extras.push(format!("region:{region_id}"));
        }
        region.tags = merge_tags(region.tags.as_ref(), extras);
    }

    for anchor in macro_layout.topology_anchors.iter_mut() {
        anchor.region_id = region_for_position(region_graph_skeleton, anchor.position)
            .map(|region| region.id.clone());
        let mut extras = vec![
            "generated".to_string(),
            "topology_anchor".to_string(),
            anchor.kind.to_string(),
        ];
        if let Some(region_id) = anchor.region_id.as_deref() {
            extras.push(format!("region:{region_id}"));
        }
        anchor.tags = merge_tags(anchor.tags.as_ref(), extras);
    }
}

fn region_corridor_kind(intent: &str) -> GeneratedRegionCorridorKind {
    match intent {
        "compatibility" => GeneratedRegionCorridorKind::Compatibility,
        "opening_access" => GeneratedRegionCorridorKind::OpeningAccess,
        "traversal_spine" => GeneratedRegionCorridorKind::TraversalSpine,
        "resource_route" => GeneratedRegionCorridorKind::ResourceRoute,
        "landmark_route" => GeneratedRegionCorridorKind::LandmarkRoute,
        "boundary_transition" => GeneratedRegionCorridorKind::BoundaryTransition,
        _ => GeneratedRegionCorridorKind::TraversalSpine,
    }
}

fn corridor_kind_label(kind: GeneratedRegionCorridorKind) -> &'static str {
    match kind {
        GeneratedRegionCorridorKind::Compatibility => "Compatibility Corridor",
        GeneratedRegionCorridorKind::OpeningAccess => "Opening Access Corridor",
        GeneratedRegionCorridorKind::TraversalSpine => "Traversal Spine",
        GeneratedRegionCorridorKind::ResourceRoute => "Resource Route",
        GeneratedRegionCorridorKind::LandmarkRoute => "Landmark Route",
        GeneratedRegionCorridorKind::BoundaryTransition => "Boundary Transition",
    }
}

fn region_by_id<'a>(
    region_graph_skeleton: &'a ProceduralRegionGraphSkeleton,
    region_id: &str,
) -> Option<&'a super::super::topology_bundles::ProceduralRegionGraphRegion> {
    region_graph_skeleton
        .regions
        .iter()
        .find(|region| region.id.as_ref() == region_id)
}

fn region_for_position(
    region_graph_skeleton: &ProceduralRegionGraphSkeleton,
    position: GridPosition,
) -> Option<&super::super::topology_bundles::ProceduralRegionGraphRegion> {
    region_graph_skeleton
        .regions
        .iter()
        .find(|region| region.area.contains(position))
}

fn region_for_rect(
    region_graph_skeleton: &ProceduralRegionGraphSkeleton,
    rect: GridRect,
) -> Option<&super::super::topology_bundles::ProceduralRegionGraphRegion> {
    region_graph_skeleton
        .regions
        .iter()
        .max_by_key(|region| overlap_area(region.area, rect))
        .filter(|region| overlap_area(region.area, rect) > 0)
}

fn overlap_area(left: GridRect, right: GridRect) -> u32 {
    let left_max = left.max_exclusive();
    let right_max = right.max_exclusive();
    let width = (left_max.x.min(right_max.x) - left.min.x.max(right.min.x)).max(0);
    let height = (left_max.y.min(right_max.y) - left.min.y.max(right.min.y)).max(0);
    u32::try_from(width.saturating_mul(height)).unwrap_or_default()
}

fn rect_center(rect: GridRect) -> GridPosition {
    GridPosition::new(
        rect.min.x + i32::try_from(rect.size.x / 2).unwrap_or_default(),
        rect.min.y + i32::try_from(rect.size.y / 2).unwrap_or_default(),
    )
}

fn inset_or_same(rect: GridRect, left: u32, right: u32, top: u32, bottom: u32) -> GridRect {
    let width = rect.size.x.saturating_sub(left.saturating_add(right));
    let height = rect.size.y.saturating_sub(top.saturating_add(bottom));
    if width == 0 || height == 0 {
        rect
    } else {
        GridRect::new(
            rect.min.x + i32::try_from(left).unwrap_or_default(),
            rect.min.y + i32::try_from(top).unwrap_or_default(),
            width,
            height,
        )
    }
}

fn water_access_lane_rect(macro_layout: &GeneratedMacroLayout, anchor: GridPosition) -> GridRect {
    let water_region = macro_layout
        .watercourse
        .regions
        .iter()
        .min_by_key(|region| rect_center(region.footprint).manhattan_distance(anchor))
        .map(|region| region.footprint)
        .unwrap_or(macro_layout.starter_clearing);
    let width = water_region.size.x.clamp(1, 2);
    let height = water_region.size.y.clamp(2, 4);
    let max = water_region.max_exclusive();
    let x = (anchor.0.x - i32::try_from(width / 2).unwrap_or_default()).clamp(
        water_region.min.x,
        max.x - i32::try_from(width).unwrap_or_default(),
    );
    let y = (anchor.0.y - i32::try_from(height / 2).unwrap_or_default()).clamp(
        water_region.min.y,
        max.y - i32::try_from(height).unwrap_or_default(),
    );
    GridRect::new(x, y, width, height)
}

fn region_connection_geometry(
    from_area: GridRect,
    to_area: GridRect,
) -> (GridRect, GridPosition, GridPosition, GridPosition) {
    let from_max = from_area.max_exclusive();
    let to_max = to_area.max_exclusive();
    if from_max.x <= to_area.min.x || to_max.x <= from_area.min.x {
        let left_to_right = from_area.min.x < to_area.min.x;
        let boundary_x = if left_to_right {
            to_area.min.x
        } else {
            from_area.min.x
        };
        let overlap_min_y = from_area.min.y.max(to_area.min.y);
        let overlap_max_y = from_max.y.min(to_max.y);
        let corridor_height =
            u32::try_from((overlap_max_y - overlap_min_y).clamp(4, 8)).unwrap_or(4);
        let top = overlap_min_y
            + ((overlap_max_y - overlap_min_y).saturating_sub(corridor_height as i32) / 2);
        let area = GridRect::new(boundary_x - 1, top, 3, corridor_height);
        let center_y = rect_center(area).0.y;
        let from_anchor = if left_to_right {
            GridPosition::new(boundary_x - 1, center_y)
        } else {
            GridPosition::new(boundary_x, center_y)
        };
        let to_anchor = if left_to_right {
            GridPosition::new(boundary_x, center_y)
        } else {
            GridPosition::new(boundary_x - 1, center_y)
        };
        return (area, from_anchor, to_anchor, rect_center(area));
    }

    let top_to_bottom = from_area.min.y < to_area.min.y;
    let boundary_y = if top_to_bottom {
        to_area.min.y
    } else {
        from_area.min.y
    };
    let overlap_min_x = from_area.min.x.max(to_area.min.x);
    let overlap_max_x = from_max.x.min(to_max.x);
    let corridor_width = u32::try_from((overlap_max_x - overlap_min_x).clamp(4, 8)).unwrap_or(4);
    let left =
        overlap_min_x + ((overlap_max_x - overlap_min_x).saturating_sub(corridor_width as i32) / 2);
    let area = GridRect::new(left, boundary_y - 1, corridor_width, 3);
    let center_x = rect_center(area).0.x;
    let from_anchor = if top_to_bottom {
        GridPosition::new(center_x, boundary_y - 1)
    } else {
        GridPosition::new(center_x, boundary_y)
    };
    let to_anchor = if top_to_bottom {
        GridPosition::new(center_x, boundary_y)
    } else {
        GridPosition::new(center_x, boundary_y - 1)
    };
    (area, from_anchor, to_anchor, rect_center(area))
}

fn frontier_band_rect(region_area: GridRect, corridor_area: GridRect) -> GridRect {
    if corridor_area.size.x <= corridor_area.size.y {
        let width = region_area.size.x.clamp(4, 6);
        let max = region_area.max_exclusive();
        let x = if corridor_area.min.x
            <= region_area.min.x + i32::try_from(region_area.size.x / 2).unwrap_or_default()
        {
            region_area.min.x
        } else {
            max.x - i32::try_from(width).unwrap_or_default()
        };
        let height = corridor_area
            .size
            .y
            .saturating_add(2)
            .clamp(3, region_area.size.y.max(3));
        let y = (corridor_area.min.y - 1).clamp(
            region_area.min.y,
            max.y - i32::try_from(height).unwrap_or_default(),
        );
        GridRect::new(x, y, width, height)
    } else {
        let height = region_area.size.y.clamp(4, 6);
        let max = region_area.max_exclusive();
        let y = if corridor_area.min.y
            <= region_area.min.y + i32::try_from(region_area.size.y / 2).unwrap_or_default()
        {
            region_area.min.y
        } else {
            max.y - i32::try_from(height).unwrap_or_default()
        };
        let width = corridor_area
            .size
            .x
            .saturating_add(2)
            .clamp(3, region_area.size.x.max(3));
        let x = (corridor_area.min.x - 1).clamp(
            region_area.min.x,
            max.x - i32::try_from(width).unwrap_or_default(),
        );
        GridRect::new(x, y, width, height)
    }
}

fn boundary_barrier_rect(region_area: GridRect, macro_layout: &GeneratedMacroLayout) -> GridRect {
    let max = region_area.max_exclusive();
    let map_width = i32::try_from(macro_layout.map_dimensions.cells.x).unwrap_or_default();
    let map_height = i32::try_from(macro_layout.map_dimensions.cells.y).unwrap_or_default();
    let thickness_x = region_area.size.x.clamp(1, 2);
    let thickness_y = region_area.size.y.clamp(1, 2);

    if region_area.min.x == 0 && max.x < map_width {
        GridRect::new(
            region_area.min.x,
            region_area.min.y,
            thickness_x,
            region_area.size.y,
        )
    } else if max.x == map_width && region_area.min.x > 0 {
        GridRect::new(
            max.x - i32::try_from(thickness_x).unwrap_or_default(),
            region_area.min.y,
            thickness_x,
            region_area.size.y,
        )
    } else if region_area.min.y == 0 {
        GridRect::new(
            region_area.min.x,
            region_area.min.y,
            region_area.size.x,
            thickness_y,
        )
    } else if max.y == map_height {
        GridRect::new(
            region_area.min.x,
            max.y - i32::try_from(thickness_y).unwrap_or_default(),
            region_area.size.x,
            thickness_y,
        )
    } else {
        GridRect::new(
            region_area.min.x,
            region_area.min.y,
            region_area.size.x,
            thickness_y,
        )
    }
}

fn frontier_water_access_lane(
    macro_layout: &GeneratedMacroLayout,
    frontier_band: GridRect,
    from_region: &super::super::topology_bundles::ProceduralRegionGraphRegion,
    to_region: &super::super::topology_bundles::ProceduralRegionGraphRegion,
) -> Option<(GeneratedTopologyRegionLayout, GeneratedTopologyAnchorLayout)> {
    let frontier_center = rect_center(frontier_band);
    let water_region = macro_layout
        .watercourse
        .regions
        .iter()
        .map(|region| region.footprint)
        .min_by_key(|water_region| {
            (
                rect_distance(*water_region, frontier_band),
                rect_center(*water_region).manhattan_distance(frontier_center),
            )
        })?;
    if rect_distance(water_region, frontier_band) > 4 {
        return None;
    }

    let lane = water_access_lane_rect(macro_layout, frontier_center);
    let lane_name = format!("{} Frontier Water Access Lane", to_region.name);
    let region = GeneratedTopologyRegionLayout::new(
        lane_name.clone(),
        GeneratedTopologyRegionKind::WaterAccessLane,
        lane,
    )
    .with_region(to_region.id.clone())
    .with_tags(boxed_tags([
        "frontier_band".to_string(),
        "frontier_water_access".to_string(),
        "generated".to_string(),
        "water_access_lane".to_string(),
        format!("region:{}", to_region.id),
        format!("related_region:{}", from_region.id),
    ]));
    let anchor = GeneratedTopologyAnchorLayout::new(
        format!("{} Focus", lane_name),
        GeneratedTopologyAnchorKind::WaterAccessLane,
        rect_center(lane),
    )
    .with_region(to_region.id.clone())
    .with_related_region(from_region.id.clone())
    .with_tags(boxed_tags([
        "frontier_band".to_string(),
        "frontier_water_access".to_string(),
        "generated".to_string(),
        "water_access_lane".to_string(),
        format!("region:{}", to_region.id),
        format!("related_region:{}", from_region.id),
    ]));
    Some((region, anchor))
}

fn append_expansion_resource_bands(
    macro_layout: &mut GeneratedMacroLayout,
    starter_region_id: Option<&str>,
) {
    let mut resource_bands = macro_layout.resource_bands.to_vec();
    let frontier_focuses = dedupe_positions(
        macro_layout
            .frontier_band_focus_anchors()
            .filter(|anchor| anchor.region_id.as_deref() != starter_region_id)
            .map(|anchor| anchor.position)
            .collect(),
    );
    let frontier_timber_positions = dedupe_positions(
        frontier_focuses
            .iter()
            .copied()
            .chain(
                macro_layout
                    .region_corridor_chokepoint_anchors()
                    .filter(|anchor| anchor.region_id.as_deref() != starter_region_id)
                    .map(|anchor| anchor.position),
            )
            .collect(),
    );
    let frontier_fishing_positions = dedupe_positions(
        macro_layout
            .topology_anchors
            .iter()
            .filter(|anchor| anchor.kind == GeneratedTopologyAnchorKind::WaterAccessLane)
            .filter(|anchor| anchor.region_id.as_deref() != starter_region_id)
            .filter(|anchor| {
                anchor
                    .tags
                    .iter()
                    .any(|tag| tag.as_ref() == "frontier_water_access")
            })
            .map(|anchor| anchor.position)
            .collect(),
    );

    if !frontier_timber_positions.is_empty() {
        resource_bands.push(GeneratedResourceBandLayout::new(
            GeneratedResourceBandKind::FrontierFallenTimber,
            frontier_timber_positions,
        ));
    }
    if !frontier_focuses.is_empty() {
        resource_bands.push(GeneratedResourceBandLayout::new(
            GeneratedResourceBandKind::FrontierBerries,
            frontier_focuses.clone(),
        ));
        resource_bands.push(GeneratedResourceBandLayout::new(
            GeneratedResourceBandKind::FrontierBarley,
            frontier_focuses,
        ));
    }
    if !frontier_fishing_positions.is_empty() {
        resource_bands.push(GeneratedResourceBandLayout::new(
            GeneratedResourceBandKind::FrontierFishing,
            frontier_fishing_positions,
        ));
    }
    resource_bands.sort_unstable_by_key(|band| band.kind);
    macro_layout.resource_bands = resource_bands.into_boxed_slice();
}

fn append_frontier_browse_habitats(
    macro_layout: &mut GeneratedMacroLayout,
    starter_region_id: Option<&str>,
) {
    let mut spawn_regions = macro_layout.spawn_regions.to_vec();
    spawn_regions.extend(
        macro_layout
            .frontier_band_regions()
            .filter(|region| region.region_id.as_deref() != starter_region_id)
            .filter_map(|region| {
                dry_frontier_habitat_area(region.area, macro_layout).map(|habitat_area| {
                    GeneratedSpawnRegionLayout::wildlife(
                        format!("{} Frontier Browse Habitat", region.name),
                        habitat_area,
                        FOREST_EDGE_WILDLIFE_HABITAT_FAMILY_ID,
                    )
                })
            }),
    );
    macro_layout.spawn_regions = spawn_regions.into_boxed_slice();
}

fn dry_frontier_habitat_area(
    frontier_band: GridRect,
    macro_layout: &GeneratedMacroLayout,
) -> Option<GridRect> {
    let frontier_center = rect_center(frontier_band);
    let max = frontier_band.max_exclusive();
    let width_targets = [
        frontier_band.size.x.min(5),
        frontier_band.size.x.min(4),
        frontier_band.size.x.min(3),
    ];
    let height_targets = [
        frontier_band.size.y.min(6),
        frontier_band.size.y.min(5),
        frontier_band.size.y.min(4),
    ];
    let mut candidates = Vec::new();
    for width in width_targets.into_iter().filter(|width| *width >= 3) {
        for height in height_targets.into_iter().filter(|height| *height >= 4) {
            let Some(max_x) = max.x.checked_sub(i32::try_from(width).unwrap_or_default()) else {
                continue;
            };
            let Some(max_y) = max.y.checked_sub(i32::try_from(height).unwrap_or_default()) else {
                continue;
            };
            for y in frontier_band.min.y..=max_y {
                for x in frontier_band.min.x..=max_x {
                    let candidate = GridRect::new(x, y, width, height);
                    if !candidate.overlaps(macro_layout.starter_clearing)
                        && !macro_layout
                            .water_regions()
                            .any(|water_region| water_region.overlaps(candidate))
                        && !macro_layout
                            .stone_ridge_regions()
                            .any(|stone_region| stone_region.overlaps(candidate))
                    {
                        candidates.push(candidate);
                    }
                }
            }
        }
    }
    candidates.into_iter().min_by_key(|candidate| {
        let center = rect_center(*candidate);
        (
            frontier_band.size.x.saturating_sub(candidate.size.x),
            frontier_band.size.y.saturating_sub(candidate.size.y),
            frontier_center.manhattan_distance(center),
            candidate.min.y,
            candidate.min.x,
        )
    })
}

fn rect_distance(left: GridRect, right: GridRect) -> u32 {
    let left_max = left.max_exclusive();
    let right_max = right.max_exclusive();
    let dx = if left_max.x < right.min.x {
        right.min.x - left_max.x
    } else if right_max.x < left.min.x {
        left.min.x - right_max.x
    } else {
        0
    };
    let dy = if left_max.y < right.min.y {
        right.min.y - left_max.y
    } else if right_max.y < left.min.y {
        left.min.y - right_max.y
    } else {
        0
    };
    u32::try_from(dx.saturating_add(dy)).unwrap_or_default()
}

fn dedupe_positions(mut positions: Vec<GridPosition>) -> Box<[GridPosition]> {
    positions.sort_unstable_by_key(|position| (position.0.y, position.0.x));
    positions.dedup();
    positions.into_boxed_slice()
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

fn merge_tags(existing: &[Box<str>], extras: impl IntoIterator<Item = String>) -> Box<[Box<str>]> {
    boxed_tags(existing.iter().map(|tag| tag.to_string()).chain(extras))
}

fn landmark_anchor_role(kind: super::super::layout::GeneratedLandmarkAnchorKind) -> &'static str {
    match kind {
        super::super::layout::GeneratedLandmarkAnchorKind::PrimaryMaterialNode => {
            "primary_material_node"
        }
        super::super::layout::GeneratedLandmarkAnchorKind::SecondaryMaterialAnchor => {
            "secondary_material_anchor"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::world::bootstrap::{ProceduralGenerationStage, preset_ids};

    #[test]
    fn topology_stage_builds_expected_terrain_features_for_bounded_v1() {
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let topology_seed = preset
            .generation_provenance(0, 0)
            .and_then(|provenance| provenance.stream_seed(ProceduralGenerationStage::Topology))
            .expect("topology stream seed should exist");

        let output = run_topology_stage(TopologyStageInput {
            preset,
            requested_seed: 0,
            attempt_index: 0,
            stage_seed: topology_seed,
            terrain_registry: TerrainRegistry::shared(),
        });
        let terrain_registry = TerrainRegistry::shared();
        let forest_kind = TerrainRegistry::shared().dense_forest();
        let water_features = output
            .terrain_features
            .iter()
            .filter(|feature| terrain_registry.is_water(feature.kind))
            .collect::<Vec<_>>();
        let forest_features = output
            .terrain_features
            .iter()
            .filter(|feature| feature.kind == forest_kind)
            .collect::<Vec<_>>();
        let stand_features = forest_features
            .iter()
            .filter(|feature| feature.resource_stand.is_some())
            .collect::<Vec<_>>();

        assert_eq!(
            output.terrain_features.len(),
            output.macro_layout.water_regions().count()
                + output.macro_layout.forest_masses.len()
                + output.macro_layout.timber_stand_areas().count()
                + output.macro_layout.stone_ridge_regions().count()
                + 4
        );
        assert_eq!(
            water_features
                .iter()
                .map(|feature| feature.footprint)
                .collect::<Vec<_>>(),
            output.macro_layout.water_regions().collect::<Vec<_>>()
        );
        assert_eq!(
            forest_features.len(),
            output.macro_layout.forest_masses.len()
                + output.macro_layout.timber_stand_areas().count()
        );
        assert_eq!(
            stand_features.len(),
            output.macro_layout.timber_stand_areas().count()
        );
        assert!(stand_features.iter().all(|feature| {
            feature
                .resource_stand
                .as_ref()
                .is_some_and(|stand| stand.node_id.as_ref() == "timber_tree")
        }));
        assert_eq!(
            output
                .terrain_features
                .iter()
                .filter(|feature| feature.kind == TerrainRegistry::shared().boundary())
                .count(),
            4
        );
    }

    #[test]
    fn topology_stage_records_named_macro_layout_anchors_and_regions() {
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let topology_seed = preset
            .generation_provenance(0, 0)
            .and_then(|provenance| provenance.stream_seed(ProceduralGenerationStage::Topology))
            .expect("topology stream seed should exist");

        let output = run_topology_stage(TopologyStageInput {
            preset,
            requested_seed: 0,
            attempt_index: 0,
            stage_seed: topology_seed,
            terrain_registry: TerrainRegistry::shared(),
        });

        assert_eq!(
            output
                .detail
                .anchors
                .iter()
                .filter(|anchor| anchor.role.as_ref() == "starter_siting_candidate")
                .count(),
            output
                .macro_layout
                .starter_siting_candidate_anchors()
                .count()
        );
        assert_eq!(
            output
                .detail
                .anchors
                .iter()
                .filter(|anchor| anchor.role.as_ref() == "shoreline_focus")
                .count(),
            output.macro_layout.shoreline_focus_anchors().count()
        );
        assert_eq!(
            output
                .detail
                .anchors
                .iter()
                .filter(|anchor| anchor.role.as_ref() == "corridor_approach")
                .count(),
            output.macro_layout.corridor_approach_anchors().count()
        );
        assert_eq!(
            output
                .detail
                .anchors
                .iter()
                .filter(|anchor| anchor.role.as_ref() == "landmark_pull")
                .map(|anchor| (anchor.position.x, anchor.position.y))
                .collect::<Vec<_>>(),
            output
                .macro_layout
                .landmark_pull_anchors()
                .map(|anchor| (anchor.position.0.x, anchor.position.0.y))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            output
                .detail
                .regions
                .iter()
                .filter(|region| region.role.as_ref() == "first_wave_build_plateau")
                .map(|region| {
                    (
                        region.name.as_ref(),
                        region.footprint.x,
                        region.footprint.y,
                        region.footprint.width,
                        region.footprint.height,
                    )
                })
                .collect::<Vec<_>>(),
            output
                .macro_layout
                .first_wave_build_plateaus()
                .map(|region| {
                    (
                        region.name.as_ref(),
                        region.area.min.x,
                        region.area.min.y,
                        region.area.size.x,
                        region.area.size.y,
                    )
                })
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn topology_stage_records_region_graph_skeleton_from_resolved_world() {
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let topology_seed = preset
            .generation_provenance(0, 0)
            .and_then(|provenance| provenance.stream_seed(ProceduralGenerationStage::Topology))
            .expect("topology stream seed should exist");

        let output = run_topology_stage(TopologyStageInput {
            preset,
            requested_seed: 0,
            attempt_index: 0,
            stage_seed: topology_seed,
            terrain_registry: TerrainRegistry::shared(),
        });

        assert_eq!(
            output.region_graph_skeleton.policy_id.as_ref(),
            "bounded-river-region-graph-v1"
        );
        assert_eq!(
            output
                .detail
                .region_graph
                .regions
                .iter()
                .map(|region| (
                    region.id.as_ref(),
                    region.role.as_ref(),
                    region.scale_band.as_ref()
                ))
                .collect::<Vec<_>>(),
            vec![
                ("opening_basin", "starter_basin", "opening"),
                ("outer_resource_front", "resource_front", "local"),
                ("stone_ridge_front", "landmark_front", "regional"),
            ]
        );
        assert_eq!(
            output
                .detail
                .region_graph
                .connections
                .iter()
                .map(|connection| {
                    (
                        connection.from_region_id.as_ref(),
                        connection.to_region_id.as_ref(),
                        connection.intent.as_ref(),
                    )
                })
                .collect::<Vec<_>>(),
            vec![
                ("opening_basin", "outer_resource_front", "opening_access"),
                (
                    "outer_resource_front",
                    "stone_ridge_front",
                    "resource_route",
                ),
            ]
        );
        assert_eq!(
            output
                .macro_layout
                .region_corridors
                .iter()
                .map(|corridor| (
                    corridor.from_region_id.as_ref(),
                    corridor.to_region_id.as_ref(),
                    corridor.kind
                ))
                .collect::<Vec<_>>(),
            vec![
                (
                    "opening_basin",
                    "outer_resource_front",
                    GeneratedRegionCorridorKind::OpeningAccess,
                ),
                (
                    "outer_resource_front",
                    "stone_ridge_front",
                    GeneratedRegionCorridorKind::ResourceRoute,
                ),
            ]
        );
        assert!(
            output
                .macro_layout
                .protected_basin_regions()
                .any(|region| region.region_id.as_deref() == Some("opening_basin"))
        );
        assert_eq!(output.macro_layout.water_access_lane_regions().count(), 3);
        assert!(
            output
                .macro_layout
                .resource_band(GeneratedResourceBandKind::FrontierFallenTimber)
                .is_some()
        );
        assert!(
            output
                .macro_layout
                .resource_band(GeneratedResourceBandKind::FrontierBerries)
                .is_some()
        );
        assert!(
            output
                .macro_layout
                .resource_band(GeneratedResourceBandKind::FrontierBarley)
                .is_some()
        );
        assert!(
            output
                .macro_layout
                .wildlife_habitat_regions()
                .any(|region| region.name.contains("Frontier Browse Habitat"))
        );
        assert!(output.detail.region_corridors.iter().any(|corridor| {
            corridor.kind.as_ref() == "opening_access"
                && corridor.from_region_id.as_ref() == "opening_basin"
                && corridor.to_region_id.as_ref() == "outer_resource_front"
        }));
        assert!(output.detail.anchors.iter().any(|anchor| {
            anchor.role.as_ref() == "region_corridor_chokepoint"
                && anchor.related_region_id.as_deref() == Some("outer_resource_front")
        }));
    }

    #[test]
    fn topology_stage_uses_shoreline_shelf_profile_for_forager_preset() {
        let registry = super::super::super::presets::ProceduralStartPresetRegistry::shared();
        let bounded = registry
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let forager = registry
            .preset(preset_ids::FORAGER_SHORE_V1)
            .expect("forager preset should exist");
        let bounded_seed = bounded
            .generation_provenance(0, 0)
            .and_then(|provenance| provenance.stream_seed(ProceduralGenerationStage::Topology))
            .expect("bounded topology stream seed should exist");
        let forager_seed = forager
            .generation_provenance(7, 0)
            .and_then(|provenance| provenance.stream_seed(ProceduralGenerationStage::Topology))
            .expect("forager topology stream seed should exist");

        let bounded_output = run_topology_stage(TopologyStageInput {
            preset: bounded,
            requested_seed: 0,
            attempt_index: 0,
            stage_seed: bounded_seed,
            terrain_registry: TerrainRegistry::shared(),
        });
        let forager_output = run_topology_stage(TopologyStageInput {
            preset: forager,
            requested_seed: 7,
            attempt_index: 0,
            stage_seed: forager_seed,
            terrain_registry: TerrainRegistry::shared(),
        });

        assert_eq!(
            forager_output.detail.landscape_archetype_id.as_ref(),
            "shoreline_shelf_bounded_v1"
        );
        assert_eq!(
            forager_output.detail.watercourse_family_id.as_ref(),
            "shoreline_shelf_watercourses_v1"
        );
        assert_eq!(
            forager_output.detail.starter_clearing_family_id.as_ref(),
            "shoreline_shelf_seeded_camp_v1"
        );
        assert_ne!(
            bounded_output
                .macro_layout
                .water_regions()
                .collect::<Vec<_>>(),
            forager_output
                .macro_layout
                .water_regions()
                .collect::<Vec<_>>()
        );
        assert_ne!(
            bounded_output.macro_layout.starter_clearing,
            forager_output.macro_layout.starter_clearing
        );
    }

    #[test]
    fn topology_stage_uses_highland_pass_profile_for_ridge_preset() {
        let registry = super::super::super::presets::ProceduralStartPresetRegistry::shared();
        let bounded = registry
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let ridge = registry
            .preset(preset_ids::RIDGE_PUSH_V1)
            .expect("ridge preset should exist");
        let bounded_seed = bounded
            .generation_provenance(0, 0)
            .and_then(|provenance| provenance.stream_seed(ProceduralGenerationStage::Topology))
            .expect("bounded topology stream seed should exist");
        let ridge_seed = ridge
            .generation_provenance(22, 0)
            .and_then(|provenance| provenance.stream_seed(ProceduralGenerationStage::Topology))
            .expect("ridge topology stream seed should exist");

        let bounded_output = run_topology_stage(TopologyStageInput {
            preset: bounded,
            requested_seed: 0,
            attempt_index: 0,
            stage_seed: bounded_seed,
            terrain_registry: TerrainRegistry::shared(),
        });
        let ridge_output = run_topology_stage(TopologyStageInput {
            preset: ridge,
            requested_seed: 22,
            attempt_index: 0,
            stage_seed: ridge_seed,
            terrain_registry: TerrainRegistry::shared(),
        });

        assert_eq!(
            ridge_output.detail.landscape_archetype_id.as_ref(),
            "highland_pass_bounded_v1"
        );
        assert_eq!(
            ridge_output.detail.traversal_corridor_family_id.as_ref(),
            "lateral_approach_corridors_v1"
        );
        assert_eq!(
            ridge_output.detail.landmark_families[0].family_id.as_ref(),
            "pass_shelf_highlands_v1"
        );
        assert_ne!(
            bounded_output
                .macro_layout
                .traversal_corridors
                .iter()
                .map(|corridor| corridor.area)
                .collect::<Vec<_>>(),
            ridge_output
                .macro_layout
                .traversal_corridors
                .iter()
                .map(|corridor| corridor.area)
                .collect::<Vec<_>>()
        );
        assert_ne!(
            bounded_output
                .macro_layout
                .stone_ridge_regions()
                .collect::<Vec<_>>(),
            ridge_output
                .macro_layout
                .stone_ridge_regions()
                .collect::<Vec<_>>()
        );
        assert_eq!(ridge_output.macro_layout.boundary_barriers.len(), 1);
        assert_eq!(
            ridge_output.macro_layout.boundary_barriers[0]
                .region_id
                .as_ref(),
            "far_pass_edge"
        );
        assert!(
            ridge_output
                .macro_layout
                .boundary_gate_anchors()
                .any(|anchor| {
                    anchor.region_id.as_deref() == Some("far_pass_edge")
                        && anchor.related_region_id.as_deref() == Some("highland_ridge_front")
                })
        );
        assert!(ridge_output.detail.boundary_barriers.iter().any(|barrier| {
            barrier.region_id.as_ref() == "far_pass_edge" && barrier.kind.as_ref() == "world_edge"
        }));
    }
}
