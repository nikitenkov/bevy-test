use bevy::reflect::TypePath;
use serde::Deserialize;
use strum::IntoStaticStr;

use crate::gameplay::catalog::vanilla_ids;
use crate::gameplay::crafting::RecipeCatalog;
use crate::gameplay::economy::catalog::identity::AuthoredId;
use crate::gameplay::economy::catalog::loading::{CatalogLoadError, load_ron_from_assets};
use crate::gameplay::economy::{ResourceCatalog, ResourceConcept, ResourceId};
use crate::gameplay::world::{GameTimeDuration, Season};
use crate::prelude::*;

pub const CROP_CATALOG_ASSET_PATH: &str = "data/economy/crops.ron";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct CropIdTag;

pub type CropId = AuthoredId<CropIdTag>;

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct CropCatalog {
    ids: Box<[CropId]>,
    keys: Box<[String]>,
    definitions: Box<[CropDefinition]>,
    by_key: HashMap<String, CropId>,
    index_by_id: HashMap<CropId, usize>,
}

impl CropCatalog {
    pub fn load_from_assets(resource_catalog: &ResourceCatalog) -> Result<Self, CatalogLoadError> {
        from_asset(
            load_ron_from_assets::<CropCatalogAsset>(CROP_CATALOG_ASSET_PATH)?,
            resource_catalog,
        )
    }

    pub fn resolve(&self, key: &str) -> Result<CropId, String> {
        self.by_key
            .get(key)
            .copied()
            .ok_or_else(|| format!("Unknown crop id: {key}"))
    }

    pub fn definition(&self, crop: CropId) -> &CropDefinition {
        self.try_definition(crop)
            .expect("crop ids passed to CropCatalog::definition must exist")
    }

    pub fn try_definition(&self, crop: CropId) -> Option<&CropDefinition> {
        self.index_by_id
            .get(&crop)
            .copied()
            .map(|index| &self.definitions[index])
    }

    pub fn key(&self, crop: CropId) -> Option<&str> {
        self.index_by_id
            .get(&crop)
            .copied()
            .map(|index| self.keys[index].as_str())
    }

    pub fn iter(&self) -> impl Iterator<Item = CropId> + '_ {
        self.ids.iter().copied()
    }

    pub fn entries(&self) -> impl Iterator<Item = (CropId, &CropDefinition)> + '_ {
        self.ids.iter().copied().zip(self.definitions.iter())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CropDefinition {
    pub label: Box<str>,
    pub unlock: Option<Unlock>,
    pub field_label: Box<str>,
    pub seed_resource: ResourceId,
    pub seed_per_cell: u16,
    pub min_field_area: u32,
    pub max_field_area: u32,
    pub harvest_resource: ResourceId,
    pub yield_per_cell: u16,
    pub untended_yield_percent: u8,
    pub presentation_id: Option<Box<str>>,
    work_steps: Box<[CropWorkDefinition]>,
}

impl CropDefinition {
    pub fn work_step(&self, kind: CropWorkKind) -> Option<&CropWorkDefinition> {
        self.work_steps.iter().find(|work| work.kind == kind)
    }

    pub fn work_steps(&self) -> impl Iterator<Item = &CropWorkDefinition> {
        self.work_steps.iter()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CropWorkDefinition {
    pub kind: CropWorkKind,
    pub seasons: Box<[Season]>,
    pub duration: Option<GameTimeDuration>,
    pub required_tool: Option<ResourceId>,
    pub presentation_id: Option<Box<str>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, IntoStaticStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
#[derive(Reflect)]
pub enum CropWorkKind {
    Plowing,
    Sowing,
    Tending,
    Harvesting,
    Inactive,
}

impl CropWorkKind {
    const ALL: [Self; 5] = [
        Self::Plowing,
        Self::Sowing,
        Self::Tending,
        Self::Harvesting,
        Self::Inactive,
    ];

    fn authored_key(self) -> &'static str {
        self.into()
    }
}

#[derive(Debug, Clone, Deserialize)]
struct CropCatalogAsset {
    crops: Vec<CropAsset>,
}

#[derive(Debug, Clone, Deserialize)]
struct CropAsset {
    id: String,
    label: String,
    unlock: Option<String>,
    field_label: String,
    seed_resource: String,
    seed_per_cell: u16,
    min_field_area: u32,
    max_field_area: u32,
    harvest_resource: String,
    yield_per_cell: u16,
    untended_yield_percent: u8,
    presentation_id: Option<String>,
    work: Vec<CropWorkAsset>,
}

#[derive(Debug, Clone, Deserialize)]
struct CropWorkAsset {
    kind: CropWorkKind,
    seasons: Vec<Season>,
    duration_hours: Option<f32>,
    required_tool: Option<String>,
    presentation_id: Option<String>,
}

fn from_asset(
    asset: CropCatalogAsset,
    resource_catalog: &ResourceCatalog,
) -> Result<CropCatalog, CatalogLoadError> {
    let mut ids = Vec::with_capacity(asset.crops.len());
    let mut keys = Vec::with_capacity(asset.crops.len());
    let mut definitions = Vec::with_capacity(asset.crops.len());
    let mut by_key = HashMap::with_capacity(asset.crops.len());
    let mut index_by_id = HashMap::with_capacity(asset.crops.len());

    for crop in asset.crops {
        let id = crop_id(&crop.id)?;
        if by_key.insert(crop.id.clone(), id).is_some() {
            return Err(CatalogLoadError::DuplicateId {
                id: crop.id.into_boxed_str(),
            });
        }

        let index = ids.len();
        ids.push(id);
        index_by_id.insert(id, index);
        keys.push(crop.id.clone());
        definitions.push(compile_crop_definition(crop, resource_catalog)?);
    }

    Ok(CropCatalog {
        ids: ids.into_boxed_slice(),
        keys: keys.into_boxed_slice(),
        definitions: definitions.into_boxed_slice(),
        by_key,
        index_by_id,
    })
}

fn crop_id(id: &str) -> Result<CropId, CatalogLoadError> {
    if id.trim().is_empty() {
        return Err(CatalogLoadError::InvalidDefinition {
            id: "<empty>".into(),
            reason: "crop id must not be empty".into(),
        });
    }

    Ok(CropId::from_authored_key(id))
}

fn compile_crop_definition(
    crop: CropAsset,
    resource_catalog: &ResourceCatalog,
) -> Result<CropDefinition, CatalogLoadError> {
    let crop_id = crop.id.clone();
    let label = required_label(&crop_id, "label", crop.label)?;
    let unlock = crop.unlock.as_deref().map(authored_unlock);
    let field_label = required_label(&crop_id, "field_label", crop.field_label)?;
    let seed_resource = resource_catalog
        .resolve(&crop.seed_resource)
        .map_err(|error| CatalogLoadError::InvalidDefinition {
            id: crop_id.clone().into_boxed_str(),
            reason: format!("unknown seed resource `{}`: {error}", crop.seed_resource)
                .into_boxed_str(),
        })?;
    let harvest_resource = resource_catalog
        .resolve(&crop.harvest_resource)
        .map_err(|error| CatalogLoadError::InvalidDefinition {
            id: crop_id.clone().into_boxed_str(),
            reason: format!(
                "unknown harvest resource `{}`: {error}",
                crop.harvest_resource
            )
            .into_boxed_str(),
        })?;
    validate_seed_resource(&crop_id, seed_resource, resource_catalog)?;

    if crop.seed_per_cell == 0 {
        return Err(CatalogLoadError::InvalidDefinition {
            id: crop_id.clone().into_boxed_str(),
            reason: "seed_per_cell must be greater than zero".into(),
        });
    }

    if crop.min_field_area == 0 {
        return Err(CatalogLoadError::InvalidDefinition {
            id: crop_id.clone().into_boxed_str(),
            reason: "min_field_area must be greater than zero".into(),
        });
    }

    if crop.max_field_area < crop.min_field_area {
        return Err(CatalogLoadError::InvalidDefinition {
            id: crop_id.clone().into_boxed_str(),
            reason: "max_field_area must be greater than or equal to min_field_area".into(),
        });
    }

    if crop.yield_per_cell == 0 {
        return Err(CatalogLoadError::InvalidDefinition {
            id: crop_id.clone().into_boxed_str(),
            reason: "yield_per_cell must be greater than zero".into(),
        });
    }

    if crop.untended_yield_percent == 0 || crop.untended_yield_percent > 100 {
        return Err(CatalogLoadError::InvalidDefinition {
            id: crop_id.clone().into_boxed_str(),
            reason: "untended_yield_percent must be between 1 and 100".into(),
        });
    }

    let work_steps = compile_work_steps(&crop_id, crop.work, resource_catalog)?;

    Ok(CropDefinition {
        label: label.into_boxed_str(),
        unlock,
        field_label: field_label.into_boxed_str(),
        seed_resource,
        seed_per_cell: crop.seed_per_cell,
        min_field_area: crop.min_field_area,
        max_field_area: crop.max_field_area,
        harvest_resource,
        yield_per_cell: crop.yield_per_cell,
        untended_yield_percent: crop.untended_yield_percent,
        presentation_id: crop.presentation_id.map(String::into_boxed_str),
        work_steps,
    })
}

fn required_label(crop_id: &str, field: &str, value: String) -> Result<String, CatalogLoadError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(CatalogLoadError::InvalidDefinition {
            id: crop_id.to_string().into_boxed_str(),
            reason: format!("{field} must not be empty").into_boxed_str(),
        });
    }

    Ok(trimmed.to_string())
}

fn compile_work_steps(
    crop_id: &str,
    work_assets: Vec<CropWorkAsset>,
    resource_catalog: &ResourceCatalog,
) -> Result<Box<[CropWorkDefinition]>, CatalogLoadError> {
    let mut seen_kinds = HashSet::with_capacity(work_assets.len());
    let mut work_steps = Vec::with_capacity(work_assets.len());

    for work in work_assets {
        if !seen_kinds.insert(work.kind) {
            return Err(CatalogLoadError::InvalidDefinition {
                id: crop_id.to_string().into_boxed_str(),
                reason: format!("duplicate work step `{}`", work.kind.authored_key())
                    .into_boxed_str(),
            });
        }
        work_steps.push(compile_work_step(crop_id, work, resource_catalog)?);
    }

    for required in CropWorkKind::ALL {
        if !seen_kinds.contains(&required) {
            return Err(CatalogLoadError::InvalidDefinition {
                id: crop_id.to_string().into_boxed_str(),
                reason: format!("missing work step `{}`", required.authored_key()).into_boxed_str(),
            });
        }
    }

    Ok(work_steps.into_boxed_slice())
}

fn compile_work_step(
    crop_id: &str,
    work: CropWorkAsset,
    resource_catalog: &ResourceCatalog,
) -> Result<CropWorkDefinition, CatalogLoadError> {
    if work.seasons.is_empty() {
        return Err(CatalogLoadError::InvalidDefinition {
            id: crop_id.to_string().into_boxed_str(),
            reason: format!(
                "work step `{}` has an empty season window",
                work.kind.authored_key()
            )
            .into_boxed_str(),
        });
    }

    let mut seen_seasons = HashSet::with_capacity(work.seasons.len());
    for season in &work.seasons {
        if !seen_seasons.insert(*season) {
            return Err(CatalogLoadError::InvalidDefinition {
                id: crop_id.to_string().into_boxed_str(),
                reason: format!(
                    "work step `{}` repeats season `{}`",
                    work.kind.authored_key(),
                    season.display_name()
                )
                .into_boxed_str(),
            });
        }
    }

    let duration = match work.duration_hours {
        Some(hours) if hours.is_finite() && hours > 0.0 => {
            Some(GameTimeDuration::from_hours_f32(hours))
        }
        Some(_) => {
            return Err(CatalogLoadError::InvalidDefinition {
                id: crop_id.to_string().into_boxed_str(),
                reason: format!(
                    "work step `{}` duration_hours must be finite and greater than zero",
                    work.kind.authored_key()
                )
                .into_boxed_str(),
            });
        }
        None if work.kind == CropWorkKind::Inactive => None,
        None => {
            return Err(CatalogLoadError::InvalidDefinition {
                id: crop_id.to_string().into_boxed_str(),
                reason: format!(
                    "work step `{}` must define duration_hours",
                    work.kind.authored_key()
                )
                .into_boxed_str(),
            });
        }
    };

    let required_tool = match work.required_tool.as_deref() {
        Some(tool_key) => {
            let tool = resource_catalog.resolve(tool_key).map_err(|error| {
                CatalogLoadError::InvalidDefinition {
                    id: crop_id.to_string().into_boxed_str(),
                    reason: format!(
                        "work step `{}` references unknown tool resource `{tool_key}`: {error}",
                        work.kind.authored_key()
                    )
                    .into_boxed_str(),
                }
            })?;
            if !resource_catalog
                .resources_for_concept(vanilla_ids::resource_concepts::CULTIVATION_TOOL)
                .any(|resource| resource == tool)
            {
                return Err(CatalogLoadError::InvalidDefinition {
                    id: crop_id.to_string().into_boxed_str(),
                    reason: format!(
                        "work step `{}` tool `{tool_key}` must provide resource concept `cultivation_tool`",
                        work.kind.authored_key()
                    )
                    .into_boxed_str(),
                });
            }
            Some(tool)
        }
        None => None,
    };

    if work.kind == CropWorkKind::Inactive {
        if duration.is_some() {
            return Err(CatalogLoadError::InvalidDefinition {
                id: crop_id.to_string().into_boxed_str(),
                reason: "work step `inactive` must not define duration_hours".into(),
            });
        }
        if required_tool.is_some() {
            return Err(CatalogLoadError::InvalidDefinition {
                id: crop_id.to_string().into_boxed_str(),
                reason: "work step `inactive` must not require a tool".into(),
            });
        }
    }

    Ok(CropWorkDefinition {
        kind: work.kind,
        seasons: work.seasons.into_boxed_slice(),
        duration,
        required_tool,
        presentation_id: work.presentation_id.map(String::into_boxed_str),
    })
}

fn validate_seed_resource(
    crop_id: &str,
    seed_resource: ResourceId,
    resource_catalog: &ResourceCatalog,
) -> Result<(), CatalogLoadError> {
    let sowable_grain = ResourceConcept::from_authored_key("sowable_grain");
    if resource_catalog
        .resources_for_concept(sowable_grain)
        .any(|resource| resource == seed_resource)
    {
        return Ok(());
    }

    Err(CatalogLoadError::InvalidDefinition {
        id: crop_id.to_string().into_boxed_str(),
        reason: format!(
            "seed resource `{}` must provide resource concept `sowable_grain`",
            resource_catalog.key(seed_resource)
        )
        .into_boxed_str(),
    })
}

pub fn validate_crop_catalog_relationships(
    crop_catalog: &CropCatalog,
    resource_catalog: &ResourceCatalog,
    recipe_catalog: &RecipeCatalog,
) -> Result<(), CatalogLoadError> {
    for (crop_id, definition) in crop_catalog.entries() {
        if definition.harvest_resource == definition.seed_resource {
            continue;
        }

        if crop_recipe_chain_exists(
            definition.harvest_resource,
            definition.seed_resource,
            recipe_catalog,
        ) {
            continue;
        }

        return Err(CatalogLoadError::InvalidDefinition {
            id: crop_catalog.key(crop_id).unwrap_or("<unknown crop>").into(),
            reason: format!(
                "harvest resource `{}` has no single-input recipe chain to seed resource `{}`",
                resource_catalog.key(definition.harvest_resource),
                resource_catalog.key(definition.seed_resource)
            )
            .into_boxed_str(),
        });
    }

    Ok(())
}

fn crop_recipe_chain_exists(
    source_resource: ResourceId,
    target_resource: ResourceId,
    recipe_catalog: &RecipeCatalog,
) -> bool {
    if source_resource == target_resource {
        return true;
    }

    let mut visited = HashSet::from([source_resource]);
    let mut frontier = VecDeque::from([source_resource]);

    while let Some(resource) = frontier.pop_front() {
        for (_recipe, definition) in recipe_catalog.entries() {
            if definition.inputs.len() != 1 {
                continue;
            }

            let input = definition.inputs[0];
            if input.amount == 0 || input.resource != resource {
                continue;
            }

            if definition
                .outputs
                .iter()
                .any(|output| output.resource == target_resource && output.amount > 0)
            {
                return true;
            }

            if definition.outputs.len() != 1 {
                continue;
            }

            let output = definition.outputs[0];
            if output.amount != 1 || output.resource == resource {
                continue;
            }

            if visited.insert(output.resource) {
                frontier.push_back(output.resource);
            }
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::crafting::{
        AuthoredRecipeDefinitionAsset, AuthoredResourceAmountAsset, RecipeCatalog,
        RecipeCatalogAsset,
    };
    use crate::gameplay::world::GameTimeConfig;

    #[test]
    fn barley_crop_resolves_from_authored_assets() {
        let resource_catalog = ResourceCatalog::load_from_assets()
            .expect("resource catalog should load from authored assets");
        let catalog = CropCatalog::load_from_assets(&resource_catalog)
            .expect("crop catalog should load from authored assets");

        let barley = catalog
            .resolve("barley")
            .expect("barley crop should resolve from authored assets");
        let definition = catalog.definition(barley);

        assert_eq!(definition.label.as_ref(), "Barley");
        assert_eq!(definition.unlock, Some(authored_unlock("cultivation")));
        assert_eq!(definition.field_label.as_ref(), "Barley Field");
        assert_eq!(
            resource_catalog.key(definition.seed_resource),
            "barley_grain"
        );
        assert_eq!(
            resource_catalog.key(definition.harvest_resource),
            "barley_sheaf"
        );
        assert_eq!(definition.seed_per_cell, 1);
        assert_eq!(definition.min_field_area, 4);
        assert_eq!(definition.max_field_area, 24);
        assert_eq!(definition.yield_per_cell, 6);
        assert_eq!(definition.untended_yield_percent, 75);
        assert_eq!(definition.presentation_id.as_deref(), Some("barley_field"));

        let plowing = definition
            .work_step(CropWorkKind::Plowing)
            .expect("barley should define plowing work");
        assert_eq!(plowing.seasons.as_ref(), &[Season::Spring]);
        assert_eq!(
            plowing.duration,
            Some(GameTimeDuration::from_hours_f32(0.5))
        );
        assert_eq!(
            plowing.required_tool,
            Some(ResourceId::from_authored_key("primitive_spud"))
        );

        assert_eq!(
            definition
                .work_step(CropWorkKind::Sowing)
                .expect("barley should define sowing work")
                .seasons
                .as_ref(),
            &[Season::Spring]
        );
        assert_eq!(
            definition
                .work_step(CropWorkKind::Tending)
                .expect("barley should define tending work")
                .seasons
                .as_ref(),
            &[Season::Summer]
        );
        assert_eq!(
            definition
                .work_step(CropWorkKind::Harvesting)
                .expect("barley should define harvesting work")
                .seasons
                .as_ref(),
            &[Season::Autumn]
        );
        assert_eq!(
            definition
                .work_step(CropWorkKind::Inactive)
                .expect("barley should define inactive work")
                .seasons
                .as_ref(),
            &[Season::Winter]
        );
    }

    #[test]
    fn crop_catalog_rejects_unknown_seed_resources() {
        let error = from_asset(
            CropCatalogAsset {
                crops: vec![test_crop_asset().with_seed_resource("unknown_seed")],
            },
            &ResourceCatalog::load_from_assets().unwrap(),
        )
        .expect_err("unknown crop seed resources should be rejected");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "barley".into(),
                reason: "unknown seed resource `unknown_seed`: Unknown resource id: unknown_seed"
                    .into(),
            }
        );
    }

    #[test]
    fn crop_catalog_rejects_unknown_harvest_resources() {
        let error = from_asset(
            CropCatalogAsset {
                crops: vec![test_crop_asset().with_harvest_resource("unknown_sheaf")],
            },
            &ResourceCatalog::load_from_assets().unwrap(),
        )
        .expect_err("unknown crop harvest resources should be rejected");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "barley".into(),
                reason:
                    "unknown harvest resource `unknown_sheaf`: Unknown resource id: unknown_sheaf"
                        .into(),
            }
        );
    }

    #[test]
    fn crop_catalog_rejects_empty_labels() {
        let error = from_asset(
            CropCatalogAsset {
                crops: vec![test_crop_asset().with_label("  ")],
            },
            &ResourceCatalog::load_from_assets().unwrap(),
        )
        .expect_err("empty crop labels should be rejected");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "barley".into(),
                reason: "label must not be empty".into(),
            }
        );
    }

    #[test]
    fn crop_catalog_rejects_empty_season_windows() {
        let error = from_asset(
            CropCatalogAsset {
                crops: vec![test_crop_asset().with_work_step(CropWorkAsset {
                    kind: CropWorkKind::Plowing,
                    seasons: Vec::new(),
                    duration_hours: Some(0.5),
                    required_tool: Some("primitive_spud".to_string()),
                    presentation_id: Some("plowed".to_string()),
                })],
            },
            &ResourceCatalog::load_from_assets().unwrap(),
        )
        .expect_err("empty crop season windows should be rejected");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "barley".into(),
                reason: "work step `plowing` has an empty season window".into(),
            }
        );
    }

    #[test]
    fn crop_catalog_rejects_seed_resources_without_sowable_grain_concept() {
        let error = from_asset(
            CropCatalogAsset {
                crops: vec![test_crop_asset().with_seed_resource("barley_sheaf")],
            },
            &ResourceCatalog::load_from_assets().unwrap(),
        )
        .expect_err("non-sowable seed resources should be rejected");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "barley".into(),
                reason:
                    "seed resource `barley_sheaf` must provide resource concept `sowable_grain`"
                        .into(),
            }
        );
    }

    #[test]
    fn crop_catalog_rejects_non_cultivation_tools() {
        let error = from_asset(
            CropCatalogAsset {
                crops: vec![test_crop_asset().with_work_step(CropWorkAsset {
                    kind: CropWorkKind::Plowing,
                    seasons: vec![Season::Spring],
                    duration_hours: Some(0.5),
                    required_tool: Some("stone_axe".to_string()),
                    presentation_id: Some("plowed".to_string()),
                })],
            },
            &ResourceCatalog::load_from_assets().unwrap(),
        )
        .expect_err("non-cultivation tools should be rejected");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "barley".into(),
                reason: "work step `plowing` tool `stone_axe` must provide resource concept `cultivation_tool`"
                    .into(),
            }
        );
    }

    #[test]
    fn crop_catalog_rejects_inactive_steps_with_duration_or_tool() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let error = from_asset(
            CropCatalogAsset {
                crops: vec![test_crop_asset().with_work_step(CropWorkAsset {
                    kind: CropWorkKind::Inactive,
                    seasons: vec![Season::Winter],
                    duration_hours: Some(1.0),
                    required_tool: None,
                    presentation_id: Some("fallow".to_string()),
                })],
            },
            &resource_catalog,
        )
        .expect_err("inactive steps should reject durations");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "barley".into(),
                reason: "work step `inactive` must not define duration_hours".into(),
            }
        );

        let error = from_asset(
            CropCatalogAsset {
                crops: vec![test_crop_asset().with_work_step(CropWorkAsset {
                    kind: CropWorkKind::Inactive,
                    seasons: vec![Season::Winter],
                    duration_hours: None,
                    required_tool: Some("primitive_spud".to_string()),
                    presentation_id: Some("fallow".to_string()),
                })],
            },
            &resource_catalog,
        )
        .expect_err("inactive steps should reject tools");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "barley".into(),
                reason: "work step `inactive` must not require a tool".into(),
            }
        );
    }

    #[test]
    fn crop_catalog_relationships_require_a_seed_recipe_chain_from_harvest_output() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let crop_catalog = CropCatalog::load_from_assets(&resource_catalog).unwrap();
        let recipe_catalog = RecipeCatalog::from_asset(
            RecipeCatalogAsset {
                recipes: vec![AuthoredRecipeDefinitionAsset {
                    id: "cook_barley_porridge".to_string(),
                    label: "Cook barley porridge".to_string(),
                    compact_label: None,
                    unlock: None,
                    workstation_routes: vec!["grain_cooking".into()],
                    workstation_execution_mode: None,
                    inputs: vec![AuthoredResourceAmountAsset {
                        resource: "barley_grain".to_string(),
                        amount: 1,
                    }],
                    outputs: vec![AuthoredResourceAmountAsset {
                        resource: "barley_porridge".to_string(),
                        amount: 1,
                    }],
                    work_duration: GameTimeDuration::from_hours_f32(1.0),
                    portable_work_duration: None,
                    ..Default::default()
                }],
            },
            &resource_catalog,
        )
        .unwrap();

        let error =
            validate_crop_catalog_relationships(&crop_catalog, &resource_catalog, &recipe_catalog)
                .expect_err("missing threshing chain should be rejected");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "barley".into(),
                reason: "harvest resource `barley_sheaf` has no single-input recipe chain to seed resource `barley_grain`"
                    .into(),
            }
        );
    }

    #[test]
    fn crop_catalog_rejects_zero_yield() {
        let error = from_asset(
            CropCatalogAsset {
                crops: vec![test_crop_asset().with_yield_per_cell(0)],
            },
            &ResourceCatalog::load_from_assets().unwrap(),
        )
        .expect_err("zero-yield crops should be rejected");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "barley".into(),
                reason: "yield_per_cell must be greater than zero".into(),
            }
        );
    }

    #[test]
    fn crop_catalog_rejects_invalid_field_area_limits() {
        let error = from_asset(
            CropCatalogAsset {
                crops: vec![test_crop_asset().with_min_field_area(0)],
            },
            &ResourceCatalog::load_from_assets().unwrap(),
        )
        .expect_err("zero min field area should be rejected");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "barley".into(),
                reason: "min_field_area must be greater than zero".into(),
            }
        );

        let error = from_asset(
            CropCatalogAsset {
                crops: vec![test_crop_asset().with_max_field_area(3)],
            },
            &ResourceCatalog::load_from_assets().unwrap(),
        )
        .expect_err("max field area below min should be rejected");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "barley".into(),
                reason: "max_field_area must be greater than or equal to min_field_area".into(),
            }
        );
    }

    #[test]
    fn barley_field_tuning_keeps_small_fields_quick_and_stress_fields_bounded() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let catalog = CropCatalog::load_from_assets(&resource_catalog).unwrap();
        let barley = catalog.resolve("barley").unwrap();
        let definition = catalog.definition(barley);
        let config = GameTimeConfig::default();

        let small_steps =
            active_work_steps_for_area(definition, definition.min_field_area, &config);
        let stress_steps =
            active_work_steps_for_area(definition, definition.max_field_area, &config);
        let season_steps = GameTimeDuration::from_seasons(1).to_fixed_steps(&config);

        assert_eq!(small_steps, 176);
        assert_eq!(stress_steps, 1056);
        assert!(small_steps < u32::from(GameTimeDuration::from_days(2).to_fixed_steps(&config)));
        assert!(stress_steps > small_steps.saturating_mul(4));
        assert!(stress_steps < u32::from(season_steps));
    }

    #[test]
    fn crop_catalog_rejects_invalid_untended_yield_percent() {
        let error = from_asset(
            CropCatalogAsset {
                crops: vec![test_crop_asset().with_untended_yield_percent(0)],
            },
            &ResourceCatalog::load_from_assets().unwrap(),
        )
        .expect_err("zero untended yield percent should be rejected");

        assert_eq!(
            error,
            CatalogLoadError::InvalidDefinition {
                id: "barley".into(),
                reason: "untended_yield_percent must be between 1 and 100".into(),
            }
        );
    }

    trait CropAssetTestExt {
        fn with_seed_resource(self, seed_resource: &str) -> Self;
        fn with_harvest_resource(self, harvest_resource: &str) -> Self;
        fn with_label(self, label: &str) -> Self;
        fn with_yield_per_cell(self, yield_per_cell: u16) -> Self;
        fn with_min_field_area(self, min_field_area: u32) -> Self;
        fn with_max_field_area(self, max_field_area: u32) -> Self;
        fn with_untended_yield_percent(self, untended_yield_percent: u8) -> Self;
        fn with_work_step(self, work_step: CropWorkAsset) -> Self;
    }

    impl CropAssetTestExt for CropAsset {
        fn with_seed_resource(mut self, seed_resource: &str) -> Self {
            self.seed_resource = seed_resource.to_string();
            self
        }

        fn with_harvest_resource(mut self, harvest_resource: &str) -> Self {
            self.harvest_resource = harvest_resource.to_string();
            self
        }

        fn with_label(mut self, label: &str) -> Self {
            self.label = label.to_string();
            self
        }

        fn with_yield_per_cell(mut self, yield_per_cell: u16) -> Self {
            self.yield_per_cell = yield_per_cell;
            self
        }

        fn with_min_field_area(mut self, min_field_area: u32) -> Self {
            self.min_field_area = min_field_area;
            self
        }

        fn with_max_field_area(mut self, max_field_area: u32) -> Self {
            self.max_field_area = max_field_area;
            self
        }

        fn with_untended_yield_percent(mut self, untended_yield_percent: u8) -> Self {
            self.untended_yield_percent = untended_yield_percent;
            self
        }

        fn with_work_step(mut self, work_step: CropWorkAsset) -> Self {
            self.work.retain(|entry| entry.kind != work_step.kind);
            self.work.push(work_step);
            self
        }
    }

    fn test_crop_asset() -> CropAsset {
        CropAsset {
            id: "barley".to_string(),
            label: "Barley".to_string(),
            unlock: Some("cultivation".to_string()),
            field_label: "Barley Field".to_string(),
            seed_resource: "barley_grain".to_string(),
            seed_per_cell: 1,
            min_field_area: 4,
            max_field_area: 24,
            harvest_resource: "barley_sheaf".to_string(),
            yield_per_cell: 6,
            untended_yield_percent: 75,
            presentation_id: Some("barley_field".to_string()),
            work: vec![
                CropWorkAsset {
                    kind: CropWorkKind::Plowing,
                    seasons: vec![Season::Spring],
                    duration_hours: Some(0.5),
                    required_tool: Some("primitive_spud".to_string()),
                    presentation_id: Some("plowed".to_string()),
                },
                CropWorkAsset {
                    kind: CropWorkKind::Sowing,
                    seasons: vec![Season::Spring],
                    duration_hours: Some(0.75),
                    required_tool: Some("primitive_spud".to_string()),
                    presentation_id: Some("sown".to_string()),
                },
                CropWorkAsset {
                    kind: CropWorkKind::Tending,
                    seasons: vec![Season::Summer],
                    duration_hours: Some(0.5),
                    required_tool: Some("primitive_spud".to_string()),
                    presentation_id: Some("sprouting".to_string()),
                },
                CropWorkAsset {
                    kind: CropWorkKind::Harvesting,
                    seasons: vec![Season::Autumn],
                    duration_hours: Some(1.0),
                    required_tool: Some("primitive_spud".to_string()),
                    presentation_id: Some("ready_to_harvest".to_string()),
                },
                CropWorkAsset {
                    kind: CropWorkKind::Inactive,
                    seasons: vec![Season::Winter],
                    duration_hours: None,
                    required_tool: None,
                    presentation_id: Some("fallow".to_string()),
                },
            ],
        }
    }

    fn active_work_steps_for_area(
        definition: &CropDefinition,
        area: u32,
        config: &GameTimeConfig,
    ) -> u32 {
        definition
            .work_steps()
            .filter_map(|step| step.duration)
            .map(|duration| u32::from(duration.to_fixed_steps(config)).saturating_mul(area))
            .sum()
    }
}
