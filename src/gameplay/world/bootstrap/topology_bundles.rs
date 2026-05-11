use super::assets::ScenarioLoadError;
use super::landscape_archetypes::{ProceduralLandscapeArchetype, ProceduralStarterClearingPolicy};
use super::layout::{
    GeneratedLayoutFamilyRole, GeneratedTopologyLayoutPolicy,
    default_mineral_ridge_family_for_traversal_corridor, generated_layout_family_registration,
};
use super::world_grammar::ProceduralGrammarWorld;
use crate::gameplay::world::{GridRect, MapDimensions};

pub const PROCEDURAL_TOPOLOGY_BUNDLE_SYNTHESIS_POLICY_ID: &str =
    "grammar-topology-bundle-synthesis-v1";
pub const PROCEDURAL_OPENING_ANCHOR_POLICY_ID: &str = "macro-layout-topology-anchors-v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralTopologyBundle {
    pub bundle_id: Box<str>,
    pub source_world_id: Box<str>,
    pub source_world_label: Box<str>,
    pub synthesis_policy_id: Box<str>,
    pub region_graph_policy_id: Box<str>,
    pub region_graph_regions: Box<[ProceduralRegionGraphRegionTemplate]>,
    pub region_graph_connections: Box<[ProceduralRegionGraphConnectionTemplate]>,
    pub watercourse_family_id: Box<str>,
    pub starter_clearing: ProceduralStarterClearingPolicy,
    pub traversal_corridor_family_id: Box<str>,
    pub landmark_family_ids: Box<[Box<str>]>,
    pub opening_anchor_policy_id: Box<str>,
    pub selection_notes: Box<[Box<str>]>,
}

impl ProceduralTopologyBundle {
    pub fn layout_policy(&self) -> GeneratedTopologyLayoutPolicy<'_> {
        GeneratedTopologyLayoutPolicy::new(
            self.watercourse_family_id.as_ref(),
            self.starter_clearing.family_id.as_ref(),
            self.traversal_corridor_family_id.as_ref(),
            self.primary_mineral_ridge_family_id(),
        )
    }

    pub fn topology_family_ids(&self) -> Box<[Box<str>]> {
        let mut family_ids = vec![
            self.watercourse_family_id.clone(),
            self.starter_clearing.family_id.clone(),
            self.traversal_corridor_family_id.clone(),
        ];
        family_ids.extend(self.landmark_family_ids.iter().cloned());
        family_ids.into_boxed_slice()
    }

    pub fn policy_signature(&self) -> String {
        let topology_family_ids = self.topology_family_ids();
        let topology_signature = topology_family_ids
            .iter()
            .map(|family_id| family_id.as_ref())
            .collect::<Vec<_>>()
            .join("+");
        format!(
            "{}+region_graph:{}:{}:{}",
            topology_signature,
            self.region_graph_policy_id,
            self.region_graph_regions.len(),
            self.region_graph_connections.len()
        )
    }

    pub fn region_graph_skeleton(
        &self,
        dimensions: MapDimensions,
        stage_seed: u64,
    ) -> ProceduralRegionGraphSkeleton {
        synthesize_region_graph_skeleton(self, dimensions, stage_seed)
    }

    fn primary_mineral_ridge_family_id(&self) -> &str {
        self.landmark_family_ids
            .first()
            .map(|family_id| family_id.as_ref())
            .expect("topology bundles should resolve one mineral ridge family")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralRegionGraphRegionTemplate {
    pub id: Box<str>,
    pub name: Box<str>,
    pub role: Box<str>,
    pub scale_band: Box<str>,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralRegionGraphConnectionTemplate {
    pub from_region_id: Box<str>,
    pub to_region_id: Box<str>,
    pub intent: Box<str>,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralRegionGraphSkeleton {
    pub policy_id: Box<str>,
    pub source_world_id: Box<str>,
    pub regions: Box<[ProceduralRegionGraphRegion]>,
    pub connections: Box<[ProceduralRegionGraphConnection]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralRegionGraphRegion {
    pub id: Box<str>,
    pub name: Box<str>,
    pub role: Box<str>,
    pub scale_band: Box<str>,
    pub area: GridRect,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralRegionGraphConnection {
    pub from_region_id: Box<str>,
    pub to_region_id: Box<str>,
    pub intent: Box<str>,
    pub tags: Box<[Box<str>]>,
}

pub struct ProceduralTopologyBundleSynthesisInput<'a> {
    pub preset_id: &'a str,
    pub path: &'a str,
    pub grammar_id: &'a str,
    pub selector_id: &'a str,
    pub world: &'a ProceduralGrammarWorld,
    pub archetype: &'a ProceduralLandscapeArchetype,
}

pub fn synthesize_topology_bundle(
    input: ProceduralTopologyBundleSynthesisInput<'_>,
) -> Result<ProceduralTopologyBundle, ScenarioLoadError> {
    let classified = classify_topology_family_ids(&input)?;
    let watercourse_family_id = require_single_family(
        &input,
        "watercourse",
        classified.watercourse_family_ids.as_slice(),
    )?;
    let starter_clearing_family_id = require_single_family(
        &input,
        "starter clearing",
        classified.starter_clearing_family_ids.as_slice(),
    )?;
    let traversal_corridor_family_id = require_single_family(
        &input,
        "traversal corridor",
        classified.traversal_corridor_family_ids.as_slice(),
    )?;
    let (landmark_family_ids, landmark_note) = resolve_landmark_family_ids(
        &input,
        traversal_corridor_family_id.as_ref(),
        classified.landmark_family_ids,
    )?;
    let region_graph_regions = input
        .world
        .region_graph
        .regions
        .iter()
        .map(|region| ProceduralRegionGraphRegionTemplate {
            id: region.id.clone(),
            name: region.label.clone(),
            role: region.role.to_string().into_boxed_str(),
            scale_band: region.scale_band.to_string().into_boxed_str(),
            tags: region.tags.clone(),
        })
        .collect::<Vec<_>>();
    let region_graph_connections = input
        .world
        .region_graph
        .connections
        .iter()
        .map(|connection| ProceduralRegionGraphConnectionTemplate {
            from_region_id: connection.from_region_id.clone(),
            to_region_id: connection.to_region_id.clone(),
            intent: connection.intent.to_string().into_boxed_str(),
            tags: connection.tags.clone(),
        })
        .collect::<Vec<_>>();
    let mut selection_notes = vec![
        format!(
            "grammar={} selector={} world={}",
            input.grammar_id, input.selector_id, input.world.id
        )
        .into_boxed_str(),
    ];
    if let Some(landmark_note) = landmark_note {
        selection_notes.push(landmark_note);
    }

    Ok(ProceduralTopologyBundle {
        bundle_id: format!(
            "{}::{}::{}::{}::{}",
            input.world.id,
            watercourse_family_id,
            starter_clearing_family_id,
            traversal_corridor_family_id,
            landmark_family_ids
                .iter()
                .map(|family_id| family_id.as_ref())
                .collect::<Vec<_>>()
                .join("+")
        )
        .into_boxed_str(),
        source_world_id: input.world.id.clone(),
        source_world_label: input.world.label.clone(),
        synthesis_policy_id: PROCEDURAL_TOPOLOGY_BUNDLE_SYNTHESIS_POLICY_ID.into(),
        region_graph_policy_id: input.world.region_graph.policy_id.clone(),
        region_graph_regions: region_graph_regions.into_boxed_slice(),
        region_graph_connections: region_graph_connections.into_boxed_slice(),
        watercourse_family_id,
        starter_clearing: ProceduralStarterClearingPolicy {
            family_id: starter_clearing_family_id,
            player_spawn_region_insets: input
                .archetype
                .topology
                .starter_clearing
                .player_spawn_region_insets,
        },
        traversal_corridor_family_id,
        landmark_family_ids: landmark_family_ids.into_boxed_slice(),
        opening_anchor_policy_id: PROCEDURAL_OPENING_ANCHOR_POLICY_ID.into(),
        selection_notes: selection_notes.into_boxed_slice(),
    })
}

fn synthesize_region_graph_skeleton(
    bundle: &ProceduralTopologyBundle,
    dimensions: MapDimensions,
    stage_seed: u64,
) -> ProceduralRegionGraphSkeleton {
    let region_count = bundle.region_graph_regions.len().max(1);
    let horizontal_bands = stage_seed & 1 == 0;
    let regions = bundle
        .region_graph_regions
        .iter()
        .enumerate()
        .map(|(index, region)| ProceduralRegionGraphRegion {
            id: region.id.clone(),
            name: region.name.clone(),
            role: region.role.clone(),
            scale_band: region.scale_band.clone(),
            area: graph_band_area(dimensions, index, region_count, horizontal_bands),
            tags: graph_tags(region.tags.iter().map(|tag| tag.as_ref())),
        })
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let connections = bundle
        .region_graph_connections
        .iter()
        .map(|connection| ProceduralRegionGraphConnection {
            from_region_id: connection.from_region_id.clone(),
            to_region_id: connection.to_region_id.clone(),
            intent: connection.intent.clone(),
            tags: graph_tags(connection.tags.iter().map(|tag| tag.as_ref())),
        })
        .collect::<Vec<_>>()
        .into_boxed_slice();

    ProceduralRegionGraphSkeleton {
        policy_id: bundle.region_graph_policy_id.clone(),
        source_world_id: bundle.source_world_id.clone(),
        regions,
        connections,
    }
}

fn graph_band_area(
    dimensions: MapDimensions,
    index: usize,
    region_count: usize,
    horizontal_bands: bool,
) -> GridRect {
    let index = u32::try_from(index).unwrap_or(u32::MAX);
    let region_count = u32::try_from(region_count).unwrap_or(u32::MAX).max(1);
    if horizontal_bands {
        let start = dimensions.cells.x.saturating_mul(index) / region_count;
        let end = dimensions.cells.x.saturating_mul(index.saturating_add(1)) / region_count;
        GridRect::new(
            i32::try_from(start).unwrap_or_default(),
            0,
            end.saturating_sub(start).max(1),
            dimensions.cells.y,
        )
    } else {
        let start = dimensions.cells.y.saturating_mul(index) / region_count;
        let end = dimensions.cells.y.saturating_mul(index.saturating_add(1)) / region_count;
        GridRect::new(
            0,
            i32::try_from(start).unwrap_or_default(),
            dimensions.cells.x,
            end.saturating_sub(start).max(1),
        )
    }
}

fn graph_tags<'a>(tags: impl IntoIterator<Item = &'a str>) -> Box<[Box<str>]> {
    let mut tags = tags.into_iter().map(str::to_string).collect::<Vec<_>>();
    tags.push("generated_region_graph".to_string());
    tags.sort();
    tags.dedup();
    tags.into_iter()
        .map(Box::<str>::from)
        .collect::<Vec<_>>()
        .into_boxed_slice()
}

#[derive(Default)]
struct ClassifiedTopologyFamilyIds {
    watercourse_family_ids: Vec<Box<str>>,
    starter_clearing_family_ids: Vec<Box<str>>,
    traversal_corridor_family_ids: Vec<Box<str>>,
    landmark_family_ids: Vec<Box<str>>,
}

fn classify_topology_family_ids(
    input: &ProceduralTopologyBundleSynthesisInput<'_>,
) -> Result<ClassifiedTopologyFamilyIds, ScenarioLoadError> {
    let mut classified = ClassifiedTopologyFamilyIds::default();

    for family_id in input.world.topology_family_ids.iter() {
        let family_id = family_id.as_ref();
        let Some(registration) = generated_layout_family_registration(family_id) else {
            return Err(invalid_topology_bundle(
                input,
                format!("unknown topology family id `{family_id}`"),
            ));
        };
        match registration.role {
            GeneratedLayoutFamilyRole::Watercourse => {
                classified.watercourse_family_ids.push(family_id.into());
            }
            GeneratedLayoutFamilyRole::StarterClearing => {
                classified
                    .starter_clearing_family_ids
                    .push(family_id.into());
            }
            GeneratedLayoutFamilyRole::TraversalCorridor => {
                classified
                    .traversal_corridor_family_ids
                    .push(family_id.into());
            }
            GeneratedLayoutFamilyRole::Landmark => {
                classified.landmark_family_ids.push(family_id.into());
            }
        }
    }

    Ok(classified)
}

fn require_single_family(
    input: &ProceduralTopologyBundleSynthesisInput<'_>,
    role: &str,
    family_ids: &[Box<str>],
) -> Result<Box<str>, ScenarioLoadError> {
    match family_ids {
        [family_id] => Ok(family_id.clone()),
        [] => Err(invalid_topology_bundle(
            input,
            format!("world `{}` must resolve one {role} family", input.world.id),
        )),
        _ => Err(invalid_topology_bundle(
            input,
            format!(
                "world `{}` resolves multiple {role} families: {}",
                input.world.id,
                family_ids
                    .iter()
                    .map(|family_id| family_id.as_ref())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )),
    }
}

fn resolve_landmark_family_ids(
    input: &ProceduralTopologyBundleSynthesisInput<'_>,
    traversal_corridor_family_id: &str,
    landmark_family_ids: Vec<Box<str>>,
) -> Result<(Vec<Box<str>>, Option<Box<str>>), ScenarioLoadError> {
    match landmark_family_ids.as_slice() {
        [family_id] => Ok((vec![family_id.clone()], None)),
        [] => {
            let Some(default_family_id) =
                default_mineral_ridge_family_for_traversal_corridor(traversal_corridor_family_id)
            else {
                return Err(invalid_topology_bundle(
                    input,
                    format!(
                        "world `{}` cannot infer a landmark family for traversal corridor `{traversal_corridor_family_id}`",
                        input.world.id
                    ),
                ));
            };
            Ok((
                vec![default_family_id.into()],
                Some(
                    format!(
                        "landmark_family_inferred_from_traversal={traversal_corridor_family_id}"
                    )
                    .into_boxed_str(),
                ),
            ))
        }
        _ => Err(invalid_topology_bundle(
            input,
            format!(
                "world `{}` resolves multiple landmark families: {}",
                input.world.id,
                landmark_family_ids
                    .iter()
                    .map(|family_id| family_id.as_ref())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )),
    }
}

fn invalid_topology_bundle(
    input: &ProceduralTopologyBundleSynthesisInput<'_>,
    reason: impl Into<Box<str>>,
) -> ScenarioLoadError {
    ScenarioLoadError::InvalidDefinition {
        scenario_id: input.preset_id.into(),
        path: input.path.into(),
        reason: reason.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::world::bootstrap::layout::generate_macro_layout_from_topology_policy;
    use crate::gameplay::world::bootstrap::world_grammar::ProceduralGrammarRegionGraph;

    #[test]
    fn topology_bundle_synthesis_uses_grammar_family_roles() {
        let archetype =
            super::super::landscape_archetypes::ProceduralLandscapeArchetypeRegistry::shared()
                .archetype("rich_bounded_v1")
                .expect("rich bounded archetype should exist");
        let world = ProceduralGrammarWorld {
            id: "synthetic_topology_world".into(),
            label: "Synthetic topology world".into(),
            landscape_archetype_id: "rich_bounded_v1".into(),
            geography_summary: "Synthetic test world".into(),
            topology_family_ids: vec![
                "shoreline_shelf_watercourses_v1".into(),
                "shoreline_shelf_seeded_camp_v1".into(),
                "lateral_approach_corridors_v1".into(),
                "pass_shelf_highlands_v1".into(),
            ]
            .into_boxed_slice(),
            region_graph: ProceduralGrammarRegionGraph::bounded_compatibility(),
            ecology_band_ids: vec!["temperate_lowland_autumn_v1".into()].into_boxed_slice(),
            pacing_knob_ids: Box::default(),
            tags: Box::default(),
        };

        let bundle = synthesize_topology_bundle(ProceduralTopologyBundleSynthesisInput {
            preset_id: "synthetic",
            path: "synthetic.ron",
            grammar_id: "seeded_camp_bounded_v1",
            selector_id: "synthetic_selector",
            world: &world,
            archetype,
        })
        .expect("grammar topology families should synthesize a bundle");
        let layout = generate_macro_layout_from_topology_policy(
            archetype.dimensions,
            archetype.terrain.boundary_thickness,
            bundle.layout_policy(),
            0,
        );

        assert_eq!(
            bundle
                .topology_family_ids()
                .iter()
                .map(|family_id| family_id.as_ref())
                .collect::<Vec<_>>(),
            vec![
                "shoreline_shelf_watercourses_v1",
                "shoreline_shelf_seeded_camp_v1",
                "lateral_approach_corridors_v1",
                "pass_shelf_highlands_v1",
            ]
        );
        assert_eq!(
            layout.watercourse.family_id.as_ref(),
            "shoreline_shelf_watercourses_v1"
        );
        assert_eq!(
            layout.starter_clearing_family_id.as_ref(),
            "shoreline_shelf_seeded_camp_v1"
        );
        assert_eq!(
            layout.stone_landmark().family_id.as_ref(),
            "pass_shelf_highlands_v1"
        );
    }

    #[test]
    fn topology_bundle_synthesis_rejects_unclassified_family_ids() {
        let archetype =
            super::super::landscape_archetypes::ProceduralLandscapeArchetypeRegistry::shared()
                .archetype("rich_bounded_v1")
                .expect("rich bounded archetype should exist");
        let world = ProceduralGrammarWorld {
            id: "broken_world".into(),
            label: "Broken world".into(),
            landscape_archetype_id: "rich_bounded_v1".into(),
            geography_summary: "Broken test world".into(),
            topology_family_ids: vec![
                "bounded_watercourses_v1".into(),
                "center_left_seeded_camp_v1".into(),
                "split_forest_edges_v1".into(),
                "unknown_family_v1".into(),
            ]
            .into_boxed_slice(),
            region_graph: ProceduralGrammarRegionGraph::bounded_compatibility(),
            ecology_band_ids: vec!["temperate_lowland_autumn_v1".into()].into_boxed_slice(),
            pacing_knob_ids: Box::default(),
            tags: Box::default(),
        };

        let error = synthesize_topology_bundle(ProceduralTopologyBundleSynthesisInput {
            preset_id: "synthetic",
            path: "synthetic.ron",
            grammar_id: "seeded_camp_bounded_v1",
            selector_id: "broken_selector",
            world: &world,
            archetype,
        })
        .expect_err("unknown topology family should fail bundle synthesis");

        assert!(matches!(
            error,
            ScenarioLoadError::InvalidDefinition { reason, .. }
                if reason.as_ref().contains("unknown topology family id `unknown_family_v1`")
        ));
    }
}
