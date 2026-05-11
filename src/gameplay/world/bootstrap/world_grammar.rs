use bevy::asset::{AssetPlugin, io::file::FileAssetReader};
use serde::Deserialize;
use strum::Display;

use super::assets::ScenarioLoadError;
use super::landscape_archetypes::ProceduralLandscapeArchetypeRegistry;
use super::layout::GeneratedResourceBandKind;
use crate::prelude::*;

pub const PROCEDURAL_WORLD_GRAMMAR_ASSET_DIR: &str = "data/world/procedural_world_grammars";

#[derive(Resource, Clone)]
pub struct ProceduralWorldGrammarRegistry {
    grammars: BTreeMap<Box<str>, ProceduralWorldGrammar>,
    #[cfg_attr(not(test), allow(dead_code))]
    ordered_ids: Box<[Box<str>]>,
}

impl ProceduralWorldGrammarRegistry {
    pub fn shared() -> &'static Self {
        Self::try_shared()
            .unwrap_or_else(|error| panic!("failed to load procedural world grammars: {error}"))
    }

    pub fn try_shared() -> Result<&'static Self, &'static ScenarioLoadError> {
        static REGISTRY: OnceLock<Result<ProceduralWorldGrammarRegistry, ScenarioLoadError>> =
            OnceLock::new();
        REGISTRY.get_or_init(Self::load_from_assets).as_ref()
    }

    pub fn load_from_assets() -> Result<Self, ScenarioLoadError> {
        let landscape_archetype_registry =
            ProceduralLandscapeArchetypeRegistry::try_shared().map_err(|error| error.clone())?;
        let directory = grammar_asset_directory();
        let mut entries = std::fs::read_dir(&directory)
            .map_err(|error| ScenarioLoadError::ReadDirectoryFailed {
                path: directory.display().to_string().into_boxed_str(),
                message: error.to_string().into_boxed_str(),
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| ScenarioLoadError::ReadDirectoryFailed {
                path: directory.display().to_string().into_boxed_str(),
                message: error.to_string().into_boxed_str(),
            })?;
        entries.sort_by_key(std::fs::DirEntry::path);

        let mut grammars = BTreeMap::new();
        let mut ordered_ids = Vec::new();
        let mut seen_ids = BTreeMap::<String, Box<str>>::new();

        for entry in entries {
            let path = entry.path();
            if path.extension().and_then(std::ffi::OsStr::to_str) != Some("ron") {
                continue;
            }

            let path_string = path.display().to_string().into_boxed_str();
            let content =
                std::fs::read_to_string(&path).map_err(|error| ScenarioLoadError::ReadFailed {
                    path: path_string.clone(),
                    message: error.to_string().into_boxed_str(),
                })?;
            let asset: ProceduralWorldGrammarAsset =
                ron::from_str(&content).map_err(|error| ScenarioLoadError::ParseFailed {
                    path: path_string.clone(),
                    message: error.to_string().into_boxed_str(),
                })?;
            if let Some(first_path) = seen_ids.get(&asset.id) {
                return Err(ScenarioLoadError::DuplicateId {
                    id: asset.id.into_boxed_str(),
                    first_path: first_path.clone(),
                    duplicate_path: path_string,
                });
            }

            let grammar = asset.into_grammar(path_string.as_ref(), landscape_archetype_registry)?;
            let grammar_id = grammar.id().to_string();
            seen_ids.insert(grammar_id.clone(), path_string);
            ordered_ids.push(Box::<str>::from(grammar_id.as_str()));
            grammars.insert(Box::<str>::from(grammar_id.as_str()), grammar);
        }

        if grammars.is_empty() {
            return Err(ScenarioLoadError::NoProceduralWorldGrammarAssetsFound {
                path: directory.display().to_string().into_boxed_str(),
            });
        }

        Ok(Self {
            grammars,
            ordered_ids: ordered_ids.into_boxed_slice(),
        })
    }

    pub fn grammar(&self, grammar_id: &str) -> Option<&ProceduralWorldGrammar> {
        self.grammars.get(grammar_id)
    }

    #[cfg(test)]
    pub fn ordered_ids(&self) -> impl Iterator<Item = &str> + '_ {
        self.ordered_ids.iter().map(|id| id.as_ref())
    }
}

impl Default for ProceduralWorldGrammarRegistry {
    fn default() -> Self {
        Self::shared().clone()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProceduralWorldGrammar {
    id: Box<str>,
    label: Box<str>,
    pub description: Box<str>,
    worlds: BTreeMap<Box<str>, ProceduralGrammarWorld>,
    selectors: BTreeMap<Box<str>, ProceduralGrammarSelector>,
    pub ecology_bands: BTreeMap<Box<str>, ProceduralGrammarEcologyBand>,
    pub pacing_knobs: BTreeMap<Box<str>, ProceduralGrammarPacingKnob>,
}

impl ProceduralWorldGrammar {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn selector(&self, selector_id: &str) -> Option<&ProceduralGrammarSelector> {
        self.selectors.get(selector_id)
    }

    pub fn ecology_band(&self, ecology_band_id: &str) -> Option<&ProceduralGrammarEcologyBand> {
        self.ecology_bands.get(ecology_band_id)
    }

    pub fn pacing_knob(&self, pacing_knob_id: &str) -> Option<&ProceduralGrammarPacingKnob> {
        self.pacing_knobs.get(pacing_knob_id)
    }

    pub fn selected_worlds(
        &self,
        selector: &ProceduralGrammarSelector,
    ) -> Vec<&ProceduralGrammarWorld> {
        selector
            .world_ids
            .iter()
            .filter_map(|world_id| self.worlds.get(world_id))
            .collect()
    }

    pub fn identity_source_id(&self, selector: &ProceduralGrammarSelector) -> Box<str> {
        format!("world_grammar::{}::{}", self.id, selector.id).into()
    }

    pub fn identity_source_label(&self, selector: &ProceduralGrammarSelector) -> Box<str> {
        format!("World grammar: {} / {}", self.label, selector.label).into()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralGrammarWorld {
    pub id: Box<str>,
    pub label: Box<str>,
    pub landscape_archetype_id: Box<str>,
    pub geography_summary: Box<str>,
    pub topology_family_ids: Box<[Box<str>]>,
    pub region_graph: ProceduralGrammarRegionGraph,
    pub ecology_band_ids: Box<[Box<str>]>,
    pub pacing_knob_ids: Box<[Box<str>]>,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralGrammarRegionGraph {
    pub policy_id: Box<str>,
    pub regions: Box<[ProceduralGrammarRegionNode]>,
    pub connections: Box<[ProceduralGrammarRegionConnectionIntent]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralGrammarRegionNode {
    pub id: Box<str>,
    pub label: Box<str>,
    pub role: ProceduralGrammarRegionRole,
    pub scale_band: ProceduralGrammarRegionScaleBand,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralGrammarRegionConnectionIntent {
    pub from_region_id: Box<str>,
    pub to_region_id: Box<str>,
    pub intent: ProceduralGrammarRegionConnectionIntentKind,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Display)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ProceduralGrammarRegionRole {
    StarterBasin,
    ResourceFront,
    TraversalGate,
    RemoteBasin,
    LandmarkFront,
    Boundary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Display)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ProceduralGrammarRegionScaleBand {
    Opening,
    Local,
    Regional,
    WorldEdge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Display)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ProceduralGrammarRegionConnectionIntentKind {
    Compatibility,
    OpeningAccess,
    TraversalSpine,
    ResourceRoute,
    LandmarkRoute,
    BoundaryTransition,
}

impl ProceduralGrammarRegionGraph {
    pub fn bounded_compatibility() -> Self {
        Self {
            policy_id: "single-region-compatibility-v1".into(),
            regions: vec![ProceduralGrammarRegionNode {
                id: "starter_region".into(),
                label: "Starter Region".into(),
                role: ProceduralGrammarRegionRole::StarterBasin,
                scale_band: ProceduralGrammarRegionScaleBand::Opening,
                tags: vec![
                    "bounded_start_compatible".into(),
                    "single_region_compatibility".into(),
                ]
                .into_boxed_slice(),
            }]
            .into_boxed_slice(),
            connections: Box::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralGrammarSelector {
    pub id: Box<str>,
    pub label: Box<str>,
    pub description: Box<str>,
    pub world_ids: Box<[Box<str>]>,
    pub pacing_knob_ids: Box<[Box<str>]>,
    pub ecology_band_ids: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralGrammarEcologyBand {
    pub id: Box<str>,
    pub label: Box<str>,
    pub biome: Box<str>,
    pub climate: Box<str>,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProceduralGrammarPacingKnob {
    pub id: Box<str>,
    pub label: Box<str>,
    pub description: Box<str>,
    pub tags: Box<[Box<str>]>,
    pub resource_band_amounts: Box<[ProceduralGrammarResourceBandAmount]>,
    pub wildlife: Option<ProceduralGrammarWildlifePacing>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProceduralGrammarResourceBandAmount {
    pub kind: GeneratedResourceBandKind,
    pub amount_per_node: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProceduralGrammarWildlifePacing {
    pub density_per_100_cells: Option<f32>,
    pub min_distance_from_clearing: Option<u32>,
    pub speed: Option<f32>,
    pub roam_start_index: Option<u8>,
}

#[derive(Debug, Deserialize)]
struct ProceduralWorldGrammarAsset {
    id: String,
    label: String,
    description: String,
    worlds: Vec<GrammarWorldAsset>,
    selectors: Vec<GrammarSelectorAsset>,
    ecology_bands: Vec<GrammarEcologyBandAsset>,
    pacing_knobs: Vec<GrammarPacingKnobAsset>,
}

#[derive(Debug, Deserialize)]
struct GrammarWorldAsset {
    id: String,
    label: String,
    landscape_archetype_id: String,
    geography_summary: String,
    topology_family_ids: Vec<String>,
    #[serde(default)]
    region_graph: Option<GrammarRegionGraphAsset>,
    ecology_band_ids: Vec<String>,
    #[serde(default)]
    pacing_knob_ids: Vec<String>,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct GrammarRegionGraphAsset {
    policy_id: String,
    regions: Vec<GrammarRegionNodeAsset>,
    #[serde(default)]
    connections: Vec<GrammarRegionConnectionIntentAsset>,
}

#[derive(Debug, Deserialize)]
struct GrammarRegionNodeAsset {
    id: String,
    label: String,
    role: ProceduralGrammarRegionRole,
    scale_band: ProceduralGrammarRegionScaleBand,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct GrammarRegionConnectionIntentAsset {
    from_region_id: String,
    to_region_id: String,
    intent: ProceduralGrammarRegionConnectionIntentKind,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct GrammarSelectorAsset {
    id: String,
    label: String,
    description: String,
    world_ids: Vec<String>,
    #[serde(default)]
    pacing_knob_ids: Vec<String>,
    #[serde(default)]
    ecology_band_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct GrammarEcologyBandAsset {
    id: String,
    label: String,
    biome: String,
    climate: String,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct GrammarPacingKnobAsset {
    id: String,
    label: String,
    description: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    resource_bands: Vec<GrammarResourceBandAmountAsset>,
    #[serde(default)]
    wildlife: Option<GrammarWildlifePacingAsset>,
}

#[derive(Debug, Deserialize)]
struct GrammarResourceBandAmountAsset {
    kind: GeneratedResourceBandKind,
    amount_per_node: u32,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(default)]
struct GrammarWildlifePacingAsset {
    density_per_100_cells: Option<f32>,
    min_distance_from_clearing: Option<u32>,
    speed: Option<f32>,
    roam_start_index: Option<u8>,
}

impl ProceduralWorldGrammarAsset {
    fn into_grammar(
        self,
        path: &str,
        landscape_archetype_registry: &ProceduralLandscapeArchetypeRegistry,
    ) -> Result<ProceduralWorldGrammar, ScenarioLoadError> {
        validate_non_empty(&self.id, path, path, "world grammar id")?;
        validate_non_empty(&self.label, &self.id, path, "world grammar label")?;
        validate_non_empty(
            &self.description,
            &self.id,
            path,
            "world grammar description",
        )?;
        if self.worlds.is_empty() {
            return Err(invalid_grammar_definition(
                &self.id,
                path,
                "world grammar must define at least one world",
            ));
        }
        if self.selectors.is_empty() {
            return Err(invalid_grammar_definition(
                &self.id,
                path,
                "world grammar must define at least one selector",
            ));
        }
        if self.ecology_bands.is_empty() {
            return Err(invalid_grammar_definition(
                &self.id,
                path,
                "world grammar must define at least one ecology band",
            ));
        }
        if self.pacing_knobs.is_empty() {
            return Err(invalid_grammar_definition(
                &self.id,
                path,
                "world grammar must define at least one pacing knob",
            ));
        }

        let ecology_bands = collect_unique(
            &self.id,
            path,
            "ecology band",
            self.ecology_bands
                .into_iter()
                .map(|band| band.into_band(&self.id, path))
                .collect::<Result<Vec<_>, _>>()?,
            |band| band.id.as_ref(),
        )?;
        let pacing_knobs = collect_unique(
            &self.id,
            path,
            "pacing knob",
            self.pacing_knobs
                .into_iter()
                .map(|knob| knob.into_knob(&self.id, path))
                .collect::<Result<Vec<_>, _>>()?,
            |knob| knob.id.as_ref(),
        )?;
        let worlds = collect_unique(
            &self.id,
            path,
            "world",
            self.worlds
                .into_iter()
                .map(|world| {
                    world.into_world(
                        &self.id,
                        path,
                        landscape_archetype_registry,
                        &ecology_bands,
                        &pacing_knobs,
                    )
                })
                .collect::<Result<Vec<_>, _>>()?,
            |world| world.id.as_ref(),
        )?;
        let selectors = collect_unique(
            &self.id,
            path,
            "selector",
            self.selectors
                .into_iter()
                .map(|selector| {
                    selector.into_selector(&self.id, path, &worlds, &ecology_bands, &pacing_knobs)
                })
                .collect::<Result<Vec<_>, _>>()?,
            |selector| selector.id.as_ref(),
        )?;

        Ok(ProceduralWorldGrammar {
            id: self.id.into_boxed_str(),
            label: self.label.into_boxed_str(),
            description: self.description.into_boxed_str(),
            worlds,
            selectors,
            ecology_bands,
            pacing_knobs,
        })
    }
}

impl GrammarWorldAsset {
    fn into_world(
        self,
        grammar_id: &str,
        path: &str,
        landscape_archetype_registry: &ProceduralLandscapeArchetypeRegistry,
        ecology_bands: &BTreeMap<Box<str>, ProceduralGrammarEcologyBand>,
        pacing_knobs: &BTreeMap<Box<str>, ProceduralGrammarPacingKnob>,
    ) -> Result<ProceduralGrammarWorld, ScenarioLoadError> {
        validate_non_empty(&self.id, grammar_id, path, "world id")?;
        validate_non_empty(&self.label, grammar_id, path, "world label")?;
        validate_non_empty(
            &self.landscape_archetype_id,
            grammar_id,
            path,
            "world landscape archetype id",
        )?;
        validate_non_empty(
            &self.geography_summary,
            grammar_id,
            path,
            "world geography summary",
        )?;
        if self.id != self.landscape_archetype_id {
            return Err(invalid_grammar_definition(
                grammar_id,
                path,
                format!(
                    "world `{}` must use its landscape archetype id as its world id",
                    self.id
                ),
            ));
        }
        if !landscape_archetype_registry.contains(&self.landscape_archetype_id) {
            return Err(invalid_grammar_definition(
                grammar_id,
                path,
                format!(
                    "world `{}` references unknown landscape archetype `{}`",
                    self.id, self.landscape_archetype_id
                ),
            ));
        }
        if self.topology_family_ids.is_empty() {
            return Err(invalid_grammar_definition(
                grammar_id,
                path,
                format!("world `{}` must name at least one topology family", self.id),
            ));
        }
        if self.ecology_band_ids.is_empty() {
            return Err(invalid_grammar_definition(
                grammar_id,
                path,
                format!("world `{}` must name at least one ecology band", self.id),
            ));
        }
        let region_graph = self.region_graph.map_or_else(
            || Ok(ProceduralGrammarRegionGraph::bounded_compatibility()),
            |region_graph| region_graph.into_region_graph(grammar_id, path, &self.id),
        )?;

        Ok(ProceduralGrammarWorld {
            id: self.id.into_boxed_str(),
            label: self.label.into_boxed_str(),
            landscape_archetype_id: self.landscape_archetype_id.into_boxed_str(),
            geography_summary: self.geography_summary.into_boxed_str(),
            topology_family_ids: validate_string_refs::<ProceduralGrammarEcologyBand>(
                grammar_id,
                path,
                "world topology family id",
                self.topology_family_ids,
                None,
            )?,
            region_graph,
            ecology_band_ids: validate_string_refs(
                grammar_id,
                path,
                "world ecology band id",
                self.ecology_band_ids,
                Some(ecology_bands),
            )?,
            pacing_knob_ids: validate_string_refs(
                grammar_id,
                path,
                "world pacing knob id",
                self.pacing_knob_ids,
                Some(pacing_knobs),
            )?,
            tags: validate_string_refs::<ProceduralGrammarEcologyBand>(
                grammar_id,
                path,
                "world tag",
                self.tags,
                None,
            )?,
        })
    }
}

impl GrammarRegionGraphAsset {
    fn into_region_graph(
        self,
        grammar_id: &str,
        path: &str,
        world_id: &str,
    ) -> Result<ProceduralGrammarRegionGraph, ScenarioLoadError> {
        validate_non_empty(&self.policy_id, grammar_id, path, "region graph policy id")?;
        if self.regions.is_empty() {
            return Err(invalid_grammar_definition(
                grammar_id,
                path,
                format!("world `{world_id}` region graph must define at least one region"),
            ));
        }

        let regions = collect_unique(
            grammar_id,
            path,
            "region graph region",
            self.regions
                .into_iter()
                .map(|region| region.into_region(grammar_id, path, world_id))
                .collect::<Result<Vec<_>, _>>()?,
            |region| region.id.as_ref(),
        )?;
        let connections = self
            .connections
            .into_iter()
            .map(|connection| connection.into_connection(grammar_id, path, world_id, &regions))
            .collect::<Result<Vec<_>, _>>()?;

        Ok(ProceduralGrammarRegionGraph {
            policy_id: self.policy_id.into_boxed_str(),
            regions: regions.into_values().collect::<Vec<_>>().into_boxed_slice(),
            connections: connections.into_boxed_slice(),
        })
    }
}

impl GrammarRegionNodeAsset {
    fn into_region(
        self,
        grammar_id: &str,
        path: &str,
        world_id: &str,
    ) -> Result<ProceduralGrammarRegionNode, ScenarioLoadError> {
        validate_non_empty(&self.id, grammar_id, path, "region graph region id")?;
        validate_non_empty(&self.label, grammar_id, path, "region graph region label")?;

        Ok(ProceduralGrammarRegionNode {
            id: self.id.into_boxed_str(),
            label: self.label.into_boxed_str(),
            role: self.role,
            scale_band: self.scale_band,
            tags: validate_string_refs::<ProceduralGrammarEcologyBand>(
                grammar_id,
                path,
                &format!("world `{world_id}` region graph region tag"),
                self.tags,
                None,
            )?,
        })
    }
}

impl GrammarRegionConnectionIntentAsset {
    fn into_connection(
        self,
        grammar_id: &str,
        path: &str,
        world_id: &str,
        regions: &BTreeMap<Box<str>, ProceduralGrammarRegionNode>,
    ) -> Result<ProceduralGrammarRegionConnectionIntent, ScenarioLoadError> {
        validate_non_empty(
            &self.from_region_id,
            grammar_id,
            path,
            "region graph connection from region id",
        )?;
        validate_non_empty(
            &self.to_region_id,
            grammar_id,
            path,
            "region graph connection to region id",
        )?;
        if self.from_region_id == self.to_region_id {
            return Err(invalid_grammar_definition(
                grammar_id,
                path,
                format!(
                    "world `{world_id}` region graph connection cannot link `{}` to itself",
                    self.from_region_id
                ),
            ));
        }
        for region_id in [&self.from_region_id, &self.to_region_id] {
            if !regions.contains_key(region_id.as_str()) {
                return Err(invalid_grammar_definition(
                    grammar_id,
                    path,
                    format!(
                        "world `{world_id}` region graph connection references unknown region `{region_id}`"
                    ),
                ));
            }
        }

        Ok(ProceduralGrammarRegionConnectionIntent {
            from_region_id: self.from_region_id.into_boxed_str(),
            to_region_id: self.to_region_id.into_boxed_str(),
            intent: self.intent,
            tags: validate_string_refs::<ProceduralGrammarEcologyBand>(
                grammar_id,
                path,
                &format!("world `{world_id}` region graph connection tag"),
                self.tags,
                None,
            )?,
        })
    }
}

impl GrammarSelectorAsset {
    fn into_selector(
        self,
        grammar_id: &str,
        path: &str,
        worlds: &BTreeMap<Box<str>, ProceduralGrammarWorld>,
        ecology_bands: &BTreeMap<Box<str>, ProceduralGrammarEcologyBand>,
        pacing_knobs: &BTreeMap<Box<str>, ProceduralGrammarPacingKnob>,
    ) -> Result<ProceduralGrammarSelector, ScenarioLoadError> {
        validate_non_empty(&self.id, grammar_id, path, "selector id")?;
        validate_non_empty(&self.label, grammar_id, path, "selector label")?;
        validate_non_empty(&self.description, grammar_id, path, "selector description")?;
        if self.world_ids.is_empty() {
            return Err(invalid_grammar_definition(
                grammar_id,
                path,
                format!("selector `{}` must include at least one world id", self.id),
            ));
        }

        Ok(ProceduralGrammarSelector {
            id: self.id.into_boxed_str(),
            label: self.label.into_boxed_str(),
            description: self.description.into_boxed_str(),
            world_ids: validate_string_refs(
                grammar_id,
                path,
                "selector world id",
                self.world_ids,
                Some(worlds),
            )?,
            pacing_knob_ids: validate_string_refs(
                grammar_id,
                path,
                "selector pacing knob id",
                self.pacing_knob_ids,
                Some(pacing_knobs),
            )?,
            ecology_band_ids: validate_string_refs(
                grammar_id,
                path,
                "selector ecology band id",
                self.ecology_band_ids,
                Some(ecology_bands),
            )?,
        })
    }
}

impl GrammarEcologyBandAsset {
    fn into_band(
        self,
        grammar_id: &str,
        path: &str,
    ) -> Result<ProceduralGrammarEcologyBand, ScenarioLoadError> {
        validate_non_empty(&self.id, grammar_id, path, "ecology band id")?;
        validate_non_empty(&self.label, grammar_id, path, "ecology band label")?;
        validate_non_empty(&self.biome, grammar_id, path, "ecology band biome")?;
        validate_non_empty(&self.climate, grammar_id, path, "ecology band climate")?;

        Ok(ProceduralGrammarEcologyBand {
            id: self.id.into_boxed_str(),
            label: self.label.into_boxed_str(),
            biome: self.biome.into_boxed_str(),
            climate: self.climate.into_boxed_str(),
            tags: validate_string_refs::<ProceduralGrammarEcologyBand>(
                grammar_id,
                path,
                "ecology band tag",
                self.tags,
                None,
            )?,
        })
    }
}

impl GrammarPacingKnobAsset {
    fn into_knob(
        self,
        grammar_id: &str,
        path: &str,
    ) -> Result<ProceduralGrammarPacingKnob, ScenarioLoadError> {
        validate_non_empty(&self.id, grammar_id, path, "pacing knob id")?;
        validate_non_empty(&self.label, grammar_id, path, "pacing knob label")?;
        validate_non_empty(
            &self.description,
            grammar_id,
            path,
            "pacing knob description",
        )?;

        let resource_band_amounts = self
            .resource_bands
            .into_iter()
            .map(|amount| amount.into_amount(grammar_id, path))
            .collect::<Result<Vec<_>, _>>()?;
        let mut seen_amount_kinds = BTreeMap::new();
        for amount in resource_band_amounts.iter() {
            if seen_amount_kinds.insert(amount.kind, ()).is_some() {
                return Err(invalid_grammar_definition(
                    grammar_id,
                    path,
                    format!(
                        "pacing knob `{}` defines `{:?}` resource amounts more than once",
                        self.id, amount.kind
                    ),
                ));
            }
        }

        Ok(ProceduralGrammarPacingKnob {
            id: self.id.into_boxed_str(),
            label: self.label.into_boxed_str(),
            description: self.description.into_boxed_str(),
            tags: validate_string_refs::<ProceduralGrammarPacingKnob>(
                grammar_id,
                path,
                "pacing knob tag",
                self.tags,
                None,
            )?,
            resource_band_amounts: resource_band_amounts.into_boxed_slice(),
            wildlife: self
                .wildlife
                .map(|wildlife| wildlife.into_pacing(grammar_id, path))
                .transpose()?,
        })
    }
}

impl GrammarResourceBandAmountAsset {
    fn into_amount(
        self,
        grammar_id: &str,
        path: &str,
    ) -> Result<ProceduralGrammarResourceBandAmount, ScenarioLoadError> {
        if self.amount_per_node == 0 {
            return Err(invalid_grammar_definition(
                grammar_id,
                path,
                format!(
                    "pacing resource amount for `{:?}` must be greater than zero",
                    self.kind
                ),
            ));
        }

        Ok(ProceduralGrammarResourceBandAmount {
            kind: self.kind,
            amount_per_node: self.amount_per_node,
        })
    }
}

impl GrammarWildlifePacingAsset {
    fn into_pacing(
        self,
        grammar_id: &str,
        path: &str,
    ) -> Result<ProceduralGrammarWildlifePacing, ScenarioLoadError> {
        if let Some(density_per_100_cells) = self.density_per_100_cells
            && (!density_per_100_cells.is_finite() || density_per_100_cells <= 0.0)
        {
            return Err(invalid_grammar_definition(
                grammar_id,
                path,
                "wildlife pacing density per 100 cells must be a positive finite number",
            ));
        }
        if let Some(speed) = self.speed
            && (!speed.is_finite() || speed <= 0.0)
        {
            return Err(invalid_grammar_definition(
                grammar_id,
                path,
                "wildlife pacing speed must be a positive finite number",
            ));
        }

        Ok(ProceduralGrammarWildlifePacing {
            density_per_100_cells: self.density_per_100_cells,
            min_distance_from_clearing: self.min_distance_from_clearing,
            speed: self.speed,
            roam_start_index: self.roam_start_index,
        })
    }
}

fn collect_unique<T>(
    grammar_id: &str,
    path: &str,
    label: &str,
    items: Vec<T>,
    id: impl Fn(&T) -> &str,
) -> Result<BTreeMap<Box<str>, T>, ScenarioLoadError> {
    let mut collected = BTreeMap::new();
    for item in items {
        let item_id = id(&item).to_string();
        if collected
            .insert(Box::<str>::from(item_id.as_str()), item)
            .is_some()
        {
            return Err(invalid_grammar_definition(
                grammar_id,
                path,
                format!("{label} `{item_id}` is declared more than once"),
            ));
        }
    }

    Ok(collected)
}

fn validate_string_refs<T>(
    grammar_id: &str,
    path: &str,
    label: &str,
    values: Vec<String>,
    known: Option<&BTreeMap<Box<str>, T>>,
) -> Result<Box<[Box<str>]>, ScenarioLoadError> {
    let mut seen = BTreeMap::<String, ()>::new();
    values
        .into_iter()
        .map(|value| {
            validate_non_empty(&value, grammar_id, path, label)?;
            if seen.insert(value.clone(), ()).is_some() {
                return Err(invalid_grammar_definition(
                    grammar_id,
                    path,
                    format!("{label} `{value}` is listed more than once"),
                ));
            }
            if let Some(known) = known
                && !known.contains_key(value.as_str())
            {
                return Err(invalid_grammar_definition(
                    grammar_id,
                    path,
                    format!("{label} `{value}` is not defined in this grammar"),
                ));
            }

            Ok(value.into_boxed_str())
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Vec::into_boxed_slice)
}

fn validate_non_empty(
    value: &str,
    grammar_id: &str,
    path: &str,
    label: &str,
) -> Result<(), ScenarioLoadError> {
    if value.trim().is_empty() {
        return Err(invalid_grammar_definition(
            grammar_id,
            path,
            format!("{label} must not be empty"),
        ));
    }

    Ok(())
}

fn invalid_grammar_definition(
    grammar_id: &str,
    path: &str,
    reason: impl Into<Box<str>>,
) -> ScenarioLoadError {
    ScenarioLoadError::InvalidDefinition {
        scenario_id: grammar_id.into(),
        path: path.into(),
        reason: reason.into(),
    }
}

fn grammar_asset_directory() -> std::path::PathBuf {
    FileAssetReader::get_base_path()
        .join(Path::new(&AssetPlugin::default().file_path))
        .join(PROCEDURAL_WORLD_GRAMMAR_ASSET_DIR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grammar_registry_loads_authored_world_vocabulary_from_assets() {
        let registry = ProceduralWorldGrammarRegistry::load_from_assets()
            .expect("world grammar assets should load");

        assert_eq!(
            registry.ordered_ids().collect::<Vec<_>>(),
            vec!["seeded_camp_bounded_v1"]
        );
        let grammar = registry
            .grammar("seeded_camp_bounded_v1")
            .expect("seeded camp grammar should exist");
        let selector = grammar
            .selector("all_bounded_worlds_v1")
            .expect("bounded selector should exist");

        assert_eq!(grammar.label(), "Seeded camp bounded world grammar (v1)");
        assert_eq!(
            selector
                .world_ids
                .iter()
                .map(|id| id.as_ref())
                .collect::<Vec<_>>(),
            vec![
                "rich_bounded_v1",
                "shoreline_shelf_bounded_v1",
                "highland_pass_bounded_v1",
            ]
        );
        assert_eq!(grammar.selected_worlds(selector).len(), 3);
        assert!(
            grammar
                .ecology_bands
                .contains_key("temperate_lowland_autumn_v1")
        );
        assert!(selector.pacing_knob_ids.is_empty());
        assert_eq!(
            grammar
                .selected_worlds(selector)
                .iter()
                .flat_map(|world| world.pacing_knob_ids.iter().map(|id| id.as_ref()))
                .collect::<Vec<_>>(),
            vec![
                "balanced_seeded_camp_opening_v1",
                "forager_bias_opening_v1",
                "long_haul_material_pressure_v1",
            ]
        );
        assert_eq!(
            grammar
                .pacing_knob("forager_bias_opening_v1")
                .expect("forager pacing knob should exist")
                .resource_band_amounts
                .len(),
            5
        );
        let rich_world = grammar
            .selected_worlds(selector)
            .into_iter()
            .find(|world| world.id.as_ref() == "rich_bounded_v1")
            .expect("rich bounded world should exist");
        assert_eq!(
            rich_world.region_graph.policy_id.as_ref(),
            "bounded-river-region-graph-v1"
        );
        assert_eq!(
            rich_world
                .region_graph
                .regions
                .iter()
                .map(|region| (region.id.as_ref(), region.role.to_string()))
                .collect::<Vec<_>>(),
            vec![
                ("opening_basin", "starter_basin".to_string()),
                ("outer_resource_front", "resource_front".to_string()),
                ("stone_ridge_front", "landmark_front".to_string()),
            ]
        );
        assert_eq!(
            rich_world
                .region_graph
                .connections
                .iter()
                .map(|connection| {
                    (
                        connection.from_region_id.as_ref(),
                        connection.to_region_id.as_ref(),
                        connection.intent.to_string(),
                    )
                })
                .collect::<Vec<_>>(),
            vec![
                (
                    "opening_basin",
                    "outer_resource_front",
                    "opening_access".to_string(),
                ),
                (
                    "outer_resource_front",
                    "stone_ridge_front",
                    "resource_route".to_string(),
                ),
            ]
        );
    }

    #[test]
    fn grammar_world_without_region_graph_uses_single_region_compatibility_skeleton() {
        let landscape_archetype_registry = ProceduralLandscapeArchetypeRegistry::shared();
        let ecology_bands = BTreeMap::from([(
            Box::<str>::from("temperate_lowland_autumn_v1"),
            ProceduralGrammarEcologyBand {
                id: "temperate_lowland_autumn_v1".into(),
                label: "Temperate lowland autumn".into(),
                biome: "temperate_lowland".into(),
                climate: "single_climate_autumn".into(),
                tags: Box::default(),
            },
        )]);
        let pacing_knobs = BTreeMap::new();

        let world = GrammarWorldAsset {
            id: "rich_bounded_v1".to_string(),
            label: "Rich bounded landscape (v1)".to_string(),
            landscape_archetype_id: "rich_bounded_v1".to_string(),
            geography_summary: "Compatibility world".to_string(),
            topology_family_ids: vec![
                "bounded_watercourses_v1".to_string(),
                "center_left_seeded_camp_v1".to_string(),
                "split_forest_edges_v1".to_string(),
                "generated_mineral_ridges_v1".to_string(),
            ],
            region_graph: None,
            ecology_band_ids: vec!["temperate_lowland_autumn_v1".to_string()],
            pacing_knob_ids: Vec::new(),
            tags: Vec::new(),
        }
        .into_world(
            "seeded_camp_bounded_v1",
            "synthetic.ron",
            landscape_archetype_registry,
            &ecology_bands,
            &pacing_knobs,
        )
        .expect("world without region graph should retain compatibility skeleton");

        assert_eq!(
            world.region_graph.policy_id.as_ref(),
            "single-region-compatibility-v1"
        );
        assert_eq!(world.region_graph.regions.len(), 1);
        assert_eq!(world.region_graph.regions[0].id.as_ref(), "starter_region");
        assert!(world.region_graph.connections.is_empty());
    }
}
