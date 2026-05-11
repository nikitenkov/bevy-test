use bevy::asset::{AssetPlugin, io::file::FileAssetReader};
use bevy::reflect::TypePath;
use serde::Deserialize;

use crate::gameplay::construction::prelude::{BuildingContentId, ConstructionCatalog};
use crate::gameplay::content_id::ContentId;
use crate::gameplay::crafting::{RecipeCatalog, RecipeId};
use crate::gameplay::farming::{CropCatalog, CropId};
use crate::gameplay::settlement::SettlementUnlockState;
use crate::prelude::*;

pub const UNLOCK_CATALOG_ASSET_PATH: &str = "data/progression/unlocks.ron";

static DEFAULT_UNLOCK_CATALOG: OnceLock<UnlockCatalog> = OnceLock::new();

pub struct ProgressionPlugin;

impl Plugin for ProgressionPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<UnlockCatalog>() {
            app.insert_resource(default_unlock_catalog().clone());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct UnlockIdTag;

pub type UnlockId = ContentId<UnlockIdTag>;
pub type Unlock = UnlockId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UnlockConst(&'static str);

impl UnlockConst {
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl AsRef<str> for UnlockConst {
    fn as_ref(&self) -> &str {
        self.0
    }
}

impl From<UnlockConst> for Unlock {
    fn from(value: UnlockConst) -> Self {
        Unlock::from(value.0)
    }
}

impl From<&UnlockConst> for Unlock {
    fn from(value: &UnlockConst) -> Self {
        Unlock::from(value.0)
    }
}

impl PartialEq<UnlockConst> for Unlock {
    fn eq(&self, other: &UnlockConst) -> bool {
        self.as_str() == other.0
    }
}

impl PartialEq<Unlock> for UnlockConst {
    fn eq(&self, other: &Unlock) -> bool {
        self.0 == other.as_str()
    }
}

pub const BASIC_SHELTER: UnlockConst = UnlockConst("basic_shelter");
pub const DURABLE_SHELTER: UnlockConst = UnlockConst("durable_shelter");
pub const STORAGE: UnlockConst = UnlockConst("storage");
pub const FOOD_PREPARATION: UnlockConst = UnlockConst("food_preparation");
pub const FOOD_PRESERVATION: UnlockConst = UnlockConst("food_preservation");
pub const GRAIN_PREPARATION: UnlockConst = UnlockConst("grain_preparation");
pub const PRIMITIVE_CRAFTING: UnlockConst = UnlockConst("primitive_crafting");
pub const HUNTING: UnlockConst = UnlockConst("hunting");
pub const STONE_TOOLMAKING: UnlockConst = UnlockConst("stone_toolmaking");
pub const CULTIVATION: UnlockConst = UnlockConst("cultivation");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnlockDefinition {
    pub id: UnlockId,
    pub label: &'static str,
    pub compact_label: &'static str,
    pub buildings: &'static [BuildingContentId],
    pub prerequisites: &'static [UnlockId],
}

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct UnlockCatalog {
    definitions: Box<[&'static UnlockDefinition]>,
    by_key: HashMap<&'static str, usize>,
}

impl Default for UnlockCatalog {
    fn default() -> Self {
        default_unlock_catalog().clone()
    }
}

impl UnlockCatalog {
    pub fn load_from_assets() -> Result<Self, UnlockCatalogLoadError> {
        let asset = load_unlock_ron_from_assets::<UnlockCatalogAsset>(UNLOCK_CATALOG_ASSET_PATH)?;
        Self::from_asset(asset)
    }

    fn from_asset(asset: UnlockCatalogAsset) -> Result<Self, UnlockCatalogLoadError> {
        let mut authored_by_id = HashMap::<String, AuthoredUnlockDefinitionAsset>::new();
        let mut authored_order = Vec::with_capacity(asset.unlocks.len());
        for authored in asset.unlocks {
            let trimmed_id = authored.id.trim();
            if trimmed_id.is_empty() {
                return Err(UnlockCatalogLoadError::InvalidDefinition {
                    id: "<missing id>".into(),
                    reason: "unlock ids must not be empty".into(),
                });
            }
            if authored_by_id.contains_key(trimmed_id) {
                return Err(UnlockCatalogLoadError::DuplicateId {
                    id: trimmed_id.into(),
                });
            }
            authored_order.push(trimmed_id.to_string());
            authored_by_id.insert(
                trimmed_id.to_string(),
                AuthoredUnlockDefinitionAsset {
                    id: trimmed_id.to_string(),
                    label: authored.label,
                    compact_label: authored.compact_label,
                    buildings: authored.buildings,
                    prerequisites: authored.prerequisites,
                },
            );
        }

        let authored_ids = authored_order
            .iter()
            .map(|id| (id.clone(), Unlock::from(id.as_str())))
            .collect::<HashMap<_, _>>();

        let mut definitions = Vec::with_capacity(authored_order.len());
        let mut by_key = HashMap::with_capacity(authored_order.len());
        for authored_id in authored_order {
            let authored = authored_by_id
                .remove(&authored_id)
                .expect("authored unlock ids should remain available while building the catalog");
            let unlock = authored_ids
                .get(authored_id.as_str())
                .cloned()
                .expect("unlock ids should map back to authored ids");
            let label = leak_string(authored.label.clone());
            if label.trim().is_empty() {
                return Err(UnlockCatalogLoadError::InvalidDefinition {
                    id: authored.id.into(),
                    reason: "label must not be empty".into(),
                });
            }
            let compact_label = authored
                .compact_label
                .clone()
                .map(leak_string)
                .unwrap_or(label);
            if compact_label.trim().is_empty() {
                return Err(UnlockCatalogLoadError::InvalidDefinition {
                    id: authored.id.into(),
                    reason: "compact_label must not be empty when provided".into(),
                });
            }

            let buildings = resolve_authored_buildings(&authored)?;
            let prerequisites = resolve_authored_prerequisites(&authored, &authored_ids)?;

            let definition: &'static UnlockDefinition = Box::leak(Box::new(UnlockDefinition {
                id: unlock,
                label,
                compact_label,
                buildings,
                prerequisites,
            }));

            by_key.insert(definition.id.as_str(), definitions.len());
            definitions.push(definition);
        }

        validate_unlock_catalog_acyclic(definitions.as_slice(), &by_key)?;

        Ok(Self {
            definitions: definitions.into_boxed_slice(),
            by_key,
        })
    }

    pub fn definitions(&self) -> impl Iterator<Item = &'static UnlockDefinition> + '_ {
        self.definitions.iter().copied()
    }

    pub fn iter(&self) -> impl Iterator<Item = Unlock> + '_ {
        self.definitions().map(|definition| definition.id.clone())
    }

    pub fn definition(&self, unlock: &Unlock) -> Option<&'static UnlockDefinition> {
        self.by_key
            .get(unlock.as_str())
            .and_then(|index| self.definitions.get(*index))
            .copied()
    }

    pub fn resolve(&self, authored_id: &str) -> Result<Unlock, String> {
        self.by_key
            .get(authored_id)
            .and_then(|index| self.definitions.get(*index))
            .map(|definition| definition.id.clone())
            .ok_or_else(|| format!("unknown unlock id `{authored_id}`"))
    }
}

pub fn default_unlock_catalog() -> &'static UnlockCatalog {
    DEFAULT_UNLOCK_CATALOG.get_or_init(|| {
        UnlockCatalog::load_from_assets()
            .expect("default unlock catalog should load from authored assets")
    })
}

fn resolve_authored_buildings(
    authored: &AuthoredUnlockDefinitionAsset,
) -> Result<&'static [BuildingContentId], UnlockCatalogLoadError> {
    let mut seen = HashSet::with_capacity(authored.buildings.len());
    let mut buildings = Vec::with_capacity(authored.buildings.len());
    for building in &authored.buildings {
        let trimmed = building.trim();
        if trimmed.is_empty() {
            return Err(UnlockCatalogLoadError::InvalidDefinition {
                id: authored.id.clone().into_boxed_str(),
                reason: "buildings must not contain empty ids".into(),
            });
        }
        let building_id = BuildingContentId::from(trimmed);
        if !seen.insert(building_id.clone()) {
            return Err(UnlockCatalogLoadError::InvalidDefinition {
                id: authored.id.clone().into_boxed_str(),
                reason: format!("duplicate building `{trimmed}`").into_boxed_str(),
            });
        }
        buildings.push(building_id);
    }
    Ok(Vec::leak(buildings))
}

fn resolve_authored_prerequisites(
    authored: &AuthoredUnlockDefinitionAsset,
    authored_ids: &HashMap<String, Unlock>,
) -> Result<&'static [Unlock], UnlockCatalogLoadError> {
    let mut seen = HashSet::with_capacity(authored.prerequisites.len());
    let mut prerequisites = Vec::with_capacity(authored.prerequisites.len());
    for prerequisite in &authored.prerequisites {
        let trimmed = prerequisite.trim();
        let Some(prerequisite_id) = authored_ids.get(trimmed) else {
            return Err(UnlockCatalogLoadError::InvalidDefinition {
                id: authored.id.clone().into_boxed_str(),
                reason: format!("unknown prerequisite unlock `{trimmed}`").into_boxed_str(),
            });
        };
        if !seen.insert(prerequisite_id.clone()) {
            return Err(UnlockCatalogLoadError::InvalidDefinition {
                id: authored.id.clone().into_boxed_str(),
                reason: format!("duplicate prerequisite unlock `{trimmed}`").into_boxed_str(),
            });
        }
        prerequisites.push(prerequisite_id.clone());
    }
    Ok(Vec::leak(prerequisites))
}

fn validate_unlock_catalog_acyclic(
    definitions: &[&'static UnlockDefinition],
    by_key: &HashMap<&'static str, usize>,
) -> Result<(), UnlockCatalogLoadError> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum VisitState {
        Visiting,
        Done,
    }

    fn visit(
        index: usize,
        definitions: &[&'static UnlockDefinition],
        by_key: &HashMap<&'static str, usize>,
        states: &mut HashMap<usize, VisitState>,
    ) -> Result<(), UnlockCatalogLoadError> {
        match states.get(&index).copied() {
            Some(VisitState::Done) => return Ok(()),
            Some(VisitState::Visiting) => {
                let definition = definitions[index];
                return Err(UnlockCatalogLoadError::InvalidDefinition {
                    id: definition.id.as_str().into(),
                    reason: "cyclic unlock prerequisite graph".into(),
                });
            }
            None => {}
        }

        states.insert(index, VisitState::Visiting);
        let definition = definitions[index];
        for prerequisite in definition.prerequisites {
            let prerequisite_index = *by_key
                .get(prerequisite.as_str())
                .expect("resolved prerequisite ids should exist in the unlock catalog");
            visit(prerequisite_index, definitions, by_key, states)?;
        }
        states.insert(index, VisitState::Done);
        Ok(())
    }

    let mut states = HashMap::with_capacity(definitions.len());
    for index in 0..definitions.len() {
        visit(index, definitions, by_key, &mut states)?;
    }
    Ok(())
}

pub fn all_unlock_ids() -> impl Iterator<Item = Unlock> + 'static {
    default_unlock_catalog().iter()
}

pub fn all_unlock_definitions() -> impl Iterator<Item = &'static UnlockDefinition> + 'static {
    default_unlock_catalog().definitions()
}

pub fn unlock_definition(unlock: impl Into<Unlock>) -> &'static UnlockDefinition {
    let unlock = unlock.into();
    default_unlock_catalog()
        .definition(&unlock)
        .unwrap_or_else(|| panic!("unknown unlock id `{unlock}`"))
}

pub fn authored_unlock(authored_id: &str) -> Unlock {
    default_unlock_catalog()
        .resolve(authored_id)
        .unwrap_or_else(|error| panic!("{error}"))
}

pub fn unlock_from_definition(definition: &UnlockDefinition) -> Unlock {
    definition.id.clone()
}

pub fn unlock_label(unlock: impl Into<Unlock>) -> &'static str {
    unlock_definition(unlock).label
}

pub fn unlock_compact_label(unlock: impl Into<Unlock>) -> &'static str {
    unlock_definition(unlock).compact_label
}

pub fn unlock_prerequisites_met(
    unlock_state: &SettlementUnlockState,
    unlock: impl Into<Unlock>,
) -> bool {
    unlock_definition(unlock)
        .prerequisites
        .iter()
        .all(|prerequisite| unlock_state.is_unlocked(prerequisite))
}

pub fn first_missing_unlock_prerequisite(
    unlock_state: &SettlementUnlockState,
    unlock: impl Into<Unlock>,
) -> Option<Unlock> {
    unlock_definition(unlock)
        .prerequisites
        .iter()
        .find(|prerequisite| !unlock_state.is_unlocked(*prerequisite))
        .cloned()
}

pub fn unlock_for_building(
    construction_catalog: &ConstructionCatalog,
    building: &BuildingContentId,
) -> Option<Unlock> {
    construction_catalog
        .definition(building)
        .and_then(|definition| definition.unlock.clone())
}

pub fn unlocked_buildings<'a>(
    construction_catalog: &'a ConstructionCatalog,
    unlock_state: &'a SettlementUnlockState,
) -> impl Iterator<Item = BuildingContentId> + 'a {
    crate::gameplay::construction::catalog::unlocked_building_content_ids(
        construction_catalog,
        unlock_state,
    )
}

pub fn unlocked_recipes<'a>(
    recipe_catalog: &'a RecipeCatalog,
    unlock_state: &'a SettlementUnlockState,
) -> impl Iterator<Item = RecipeId> + 'a {
    recipe_catalog
        .entries()
        .filter_map(move |(recipe, definition)| {
            definition.unlock.as_ref().map_or(Some(recipe), |unlock| {
                unlock_state.is_unlocked(unlock).then_some(recipe)
            })
        })
}

pub fn is_building_unlocked(
    construction_catalog: &ConstructionCatalog,
    unlock_state: &SettlementUnlockState,
    building: impl std::borrow::Borrow<BuildingContentId>,
) -> bool {
    crate::gameplay::construction::catalog::is_building_content_unlocked_for_settlement(
        construction_catalog,
        unlock_state,
        building.borrow(),
    )
}

pub fn is_recipe_unlocked(
    recipe_catalog: &RecipeCatalog,
    unlock_state: &SettlementUnlockState,
    recipe: RecipeId,
) -> bool {
    recipe_catalog
        .recipe_definition(recipe)
        .is_some_and(|definition| {
            definition
                .unlock
                .as_ref()
                .is_none_or(|unlock| unlock_state.is_unlocked(unlock))
        })
}

pub fn is_crop_unlocked(
    crop_catalog: &CropCatalog,
    unlock_state: &SettlementUnlockState,
    crop: CropId,
) -> bool {
    crop_catalog
        .definition(crop)
        .unlock
        .as_ref()
        .is_none_or(|unlock| unlock_state.is_unlocked(unlock))
}

pub fn apply_unlock(unlock_state: &mut SettlementUnlockState, unlock: impl Into<Unlock>) -> bool {
    let unlock = unlock.into();
    if unlock_state.is_unlocked(&unlock) || !unlock_prerequisites_met(unlock_state, &unlock) {
        return false;
    }

    unlock_state.unlock(unlock);
    true
}

#[derive(Debug, Deserialize)]
struct UnlockCatalogAsset {
    unlocks: Vec<AuthoredUnlockDefinitionAsset>,
}

#[derive(Debug, Deserialize)]
struct AuthoredUnlockDefinitionAsset {
    id: String,
    label: String,
    #[serde(default)]
    compact_label: Option<String>,
    #[serde(default)]
    buildings: Vec<String>,
    #[serde(default)]
    prerequisites: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnlockCatalogLoadError {
    ReadFailed { path: Box<str>, message: Box<str> },
    ParseFailed { path: Box<str>, message: Box<str> },
    DuplicateId { id: Box<str> },
    InvalidDefinition { id: Box<str>, reason: Box<str> },
}

impl fmt::Display for UnlockCatalogLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadFailed { path, message } => {
                write!(f, "failed to read unlock catalog at {path}: {message}")
            }
            Self::ParseFailed { path, message } => {
                write!(f, "failed to parse unlock catalog at {path}: {message}")
            }
            Self::DuplicateId { id } => write!(f, "duplicate unlock id `{id}`"),
            Self::InvalidDefinition { id, reason } => {
                write!(f, "invalid unlock definition for `{id}`: {reason}")
            }
        }
    }
}

impl std::error::Error for UnlockCatalogLoadError {}

fn load_unlock_ron_from_assets<T: for<'de> Deserialize<'de>>(
    path: &str,
) -> Result<T, UnlockCatalogLoadError> {
    let resolved_path = FileAssetReader::get_base_path()
        .join(Path::new(&AssetPlugin::default().file_path))
        .join(path);
    let content = std::fs::read_to_string(&resolved_path).map_err(|error| {
        UnlockCatalogLoadError::ReadFailed {
            path: resolved_path.display().to_string().into_boxed_str(),
            message: error.to_string().into_boxed_str(),
        }
    })?;

    ron::from_str(&content).map_err(|error| UnlockCatalogLoadError::ParseFailed {
        path: resolved_path.display().to_string().into_boxed_str(),
        message: error.to_string().into_boxed_str(),
    })
}

fn leak_string(value: String) -> &'static str {
    Box::leak(value.into_boxed_str())
}

#[cfg(test)]
pub fn test_unlock_catalog() -> UnlockCatalog {
    default_unlock_catalog().clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::crafting::RecipeId;
    use crate::gameplay::settlement::{ConstructionSite, PlayerControlledSettlement};
    use crate::gameplay::testing::runtime::bootstrapped_gameplay_app;
    use crate::prelude::ResourceAmount;

    fn unlock(id: &str) -> Unlock {
        authored_unlock(id)
    }

    fn recipe(id: &str) -> RecipeId {
        crate::gameplay::crafting::test_recipe_id(id)
    }

    fn assert_unlock_definition_matches(
        unlock: Unlock,
        label: &'static str,
        compact_label: &'static str,
        buildings: &[&str],
        prerequisites: &[Unlock],
    ) {
        let definition = unlock_definition(&unlock);
        assert_eq!(definition.label, label);
        assert_eq!(definition.compact_label, compact_label);
        assert_eq!(
            definition.buildings,
            buildings
                .iter()
                .map(|building| BuildingContentId::from(*building))
                .collect::<Vec<_>>()
                .as_slice()
        );
        assert_eq!(definition.prerequisites, prerequisites);
    }

    fn assert_unlock_includes_recipes(
        recipe_catalog: &RecipeCatalog,
        unlock: Unlock,
        expected_authored_ids: &[&str],
    ) {
        let actual = crate::gameplay::crafting::recipes_for_unlock(recipe_catalog, unlock.clone())
            .map(|recipe| recipe_catalog.key(recipe))
            .collect::<Vec<_>>();
        for authored_id in expected_authored_ids {
            assert!(
                actual.contains(authored_id),
                "unlock `{}` should include recipe `{authored_id}`, got {:?}",
                unlock.as_str(),
                actual
            );
        }
    }

    fn assert_recipe_requires_unlock(
        recipe_catalog: &RecipeCatalog,
        authored_recipe_id: &str,
        unlock: &Unlock,
    ) {
        assert_eq!(
            crate::gameplay::crafting::unlock_for_recipe(
                recipe_catalog,
                recipe(authored_recipe_id)
            ),
            Some(unlock.clone())
        );
    }

    #[test]
    fn unlock_catalog_exposes_the_visible_mvp_nodes_and_payloads() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let definitions: Vec<_> = all_unlock_definitions().collect();
        assert!(!definitions.is_empty());

        for definition in &definitions {
            let unlock = authored_unlock(definition.id.as_str());
            assert_eq!(unlock_label(&unlock), definition.label);
            assert_eq!(unlock_compact_label(&unlock), definition.compact_label);
        }

        let basic_shelter = unlock("basic_shelter");
        let durable_shelter = unlock("durable_shelter");
        let storage = unlock("storage");
        let food_preparation = unlock("food_preparation");
        let food_preservation = unlock("food_preservation");
        let grain_preparation = unlock("grain_preparation");
        let primitive_crafting = unlock("primitive_crafting");
        let hunting = unlock("hunting");

        assert_unlock_definition_matches(
            basic_shelter.clone(),
            "Basic Shelter",
            "Shelter",
            &["tent"],
            &[],
        );
        assert_unlock_definition_matches(
            durable_shelter.clone(),
            "Durable Shelter",
            "Durable Shelter",
            &["hut"],
            &[basic_shelter.clone()],
        );
        assert_unlock_definition_matches(
            storage.clone(),
            "Storage",
            "Storage",
            &["storage_hut"],
            &[],
        );
        assert_unlock_definition_matches(
            food_preparation.clone(),
            "Food Preparation",
            "Food Prep",
            &["campfire"],
            &[],
        );
        assert_unlock_includes_recipes(
            &recipe_catalog,
            food_preparation.clone(),
            &["cook_fish", "cook_meat"],
        );
        assert_recipe_requires_unlock(&recipe_catalog, "cook_fish", &food_preparation);
        assert_recipe_requires_unlock(&recipe_catalog, "cook_meat", &food_preparation);
        assert_unlock_definition_matches(
            grain_preparation.clone(),
            "Grain Preparation",
            "Grain Prep",
            &[],
            &[food_preparation.clone()],
        );
        assert_unlock_includes_recipes(
            &recipe_catalog,
            grain_preparation.clone(),
            &["thresh_barley_sheaves", "cook_barley_porridge"],
        );
        assert_recipe_requires_unlock(&recipe_catalog, "thresh_barley_sheaves", &grain_preparation);
        let thresh_barley_sheaves = recipe_catalog
            .resolve("thresh_barley_sheaves")
            .expect("grain preparation tests should resolve the threshing recipe");
        assert_eq!(
            recipe_catalog.definition(thresh_barley_sheaves).inputs,
            &[ResourceAmount::new(test_id("barley_sheaf"), 1)]
        );
        assert_eq!(
            recipe_catalog.definition(thresh_barley_sheaves).outputs,
            &[ResourceAmount::new(test_id("barley_grain"), 1)]
        );
        assert_recipe_requires_unlock(&recipe_catalog, "cook_barley_porridge", &grain_preparation);
        let cook_barley_porridge = recipe_catalog
            .resolve("cook_barley_porridge")
            .expect("grain preparation tests should resolve the porridge recipe");
        assert_eq!(
            recipe_catalog.definition(cook_barley_porridge).inputs,
            &[ResourceAmount::new(test_id("barley_grain"), 1)]
        );
        assert_unlock_definition_matches(
            food_preservation.clone(),
            "Food Preservation",
            "Preserve",
            &["drying_rack"],
            &[food_preparation.clone()],
        );
        assert_unlock_includes_recipes(
            &recipe_catalog,
            food_preservation.clone(),
            &["dry_fish", "dry_meat"],
        );
        assert_recipe_requires_unlock(&recipe_catalog, "dry_fish", &food_preservation);
        assert_recipe_requires_unlock(&recipe_catalog, "dry_meat", &food_preservation);
        assert_unlock_definition_matches(
            primitive_crafting.clone(),
            "Primitive Crafting",
            "Crafting",
            &["crafters_hut"],
            &[],
        );
        assert_unlock_includes_recipes(
            &recipe_catalog,
            primitive_crafting.clone(),
            &["craft_wooden_harpoon", "craft_primitive_knife"],
        );
        assert_recipe_requires_unlock(&recipe_catalog, "craft_wooden_harpoon", &primitive_crafting);
        assert_recipe_requires_unlock(
            &recipe_catalog,
            "craft_primitive_knife",
            &primitive_crafting,
        );
        assert_unlock_definition_matches(
            hunting.clone(),
            "Hunting",
            "Hunting",
            &[],
            &[primitive_crafting.clone()],
        );
        assert_unlock_includes_recipes(&recipe_catalog, hunting.clone(), &["craft_wooden_spear"]);
        assert_recipe_requires_unlock(&recipe_catalog, "craft_wooden_spear", &hunting);
        let stone_toolmaking = unlock("stone_toolmaking");
        assert_unlock_definition_matches(
            stone_toolmaking.clone(),
            "Stone Toolmaking",
            "Toolmaking",
            &[],
            &[primitive_crafting.clone()],
        );
        assert_unlock_includes_recipes(
            &recipe_catalog,
            stone_toolmaking.clone(),
            &["craft_stone_axe"],
        );
        assert_recipe_requires_unlock(&recipe_catalog, "craft_stone_axe", &stone_toolmaking);
        let cultivation = unlock("cultivation");
        assert_unlock_definition_matches(
            cultivation.clone(),
            "Cultivation",
            "Cultivation",
            &[],
            &[unlock("grain_preparation"), stone_toolmaking.clone()],
        );
        assert_unlock_includes_recipes(
            &recipe_catalog,
            cultivation.clone(),
            &["craft_primitive_spud"],
        );
        assert_recipe_requires_unlock(&recipe_catalog, "craft_primitive_spud", &cultivation);
    }

    #[test]
    fn unlock_catalog_rejects_unknown_prerequisite_ids() {
        let error = UnlockCatalog::from_asset(UnlockCatalogAsset {
            unlocks: vec![AuthoredUnlockDefinitionAsset {
                id: "new_unlock".to_string(),
                label: "New Unlock".to_string(),
                compact_label: None,
                buildings: vec![],
                prerequisites: vec!["missing_unlock".to_string()],
            }],
        })
        .unwrap_err();

        assert_eq!(
            error,
            UnlockCatalogLoadError::InvalidDefinition {
                id: "new_unlock".into(),
                reason: "unknown prerequisite unlock `missing_unlock`".into(),
            }
        );
    }

    #[test]
    fn unlock_catalog_rejects_cyclic_prerequisites() {
        let error = UnlockCatalog::from_asset(UnlockCatalogAsset {
            unlocks: vec![
                AuthoredUnlockDefinitionAsset {
                    id: "a".to_string(),
                    label: "A".to_string(),
                    compact_label: None,
                    buildings: vec![],
                    prerequisites: vec!["b".to_string()],
                },
                AuthoredUnlockDefinitionAsset {
                    id: "b".to_string(),
                    label: "B".to_string(),
                    compact_label: None,
                    buildings: vec![],
                    prerequisites: vec!["a".to_string()],
                },
            ],
        })
        .unwrap_err();

        assert_eq!(
            error,
            UnlockCatalogLoadError::InvalidDefinition {
                id: "a".into(),
                reason: "cyclic unlock prerequisite graph".into(),
            }
        );
    }

    #[test]
    fn unlock_application_immediately_enables_buildings_and_recipes_for_one_settlement() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let mut unlock_state = SettlementUnlockState::default();
        let food_preparation = unlock("food_preparation");
        let food_preservation = unlock("food_preservation");
        let grain_preparation = unlock("grain_preparation");
        let primitive_crafting = unlock("primitive_crafting");
        let hunting = unlock("hunting");
        let stone_toolmaking = unlock("stone_toolmaking");
        let cultivation = unlock("cultivation");

        assert!(apply_unlock(&mut unlock_state, &food_preparation));
        assert!(apply_unlock(&mut unlock_state, &food_preservation));
        assert!(apply_unlock(&mut unlock_state, &grain_preparation));
        assert!(apply_unlock(&mut unlock_state, &primitive_crafting));
        assert!(apply_unlock(&mut unlock_state, &hunting));
        assert!(apply_unlock(&mut unlock_state, &stone_toolmaking));
        assert!(apply_unlock(&mut unlock_state, &cultivation));
        assert!(!apply_unlock(&mut unlock_state, &food_preparation));

        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        assert!(is_building_unlocked(
            &construction_catalog,
            &unlock_state,
            &BuildingContentId::from("campfire")
        ));
        assert!(is_building_unlocked(
            &construction_catalog,
            &unlock_state,
            &BuildingContentId::from("drying_rack")
        ));
        assert!(is_building_unlocked(
            &construction_catalog,
            &unlock_state,
            &BuildingContentId::from("crafters_hut")
        ));
        assert!(!is_building_unlocked(
            &construction_catalog,
            &unlock_state,
            &BuildingContentId::from("hut")
        ));
        assert!(is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("cook_fish")
        ));
        assert!(is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("cook_meat")
        ));
        assert!(is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("dry_fish")
        ));
        assert!(is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("dry_meat")
        ));
        assert!(is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("craft_wooden_harpoon"),
        ));
        assert!(is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("craft_primitive_knife"),
        ));
        assert!(is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("craft_wooden_spear"),
        ));
        assert!(is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("craft_stone_axe"),
        ));
        assert!(is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("craft_primitive_spud"),
        ));
    }

    #[test]
    fn food_preservation_requires_food_preparation_first() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let mut unlock_state = SettlementUnlockState::default();
        let food_preparation = unlock("food_preparation");
        let food_preservation = unlock("food_preservation");

        assert!(!apply_unlock(&mut unlock_state, &food_preservation));
        assert!(!is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("dry_fish")
        ));

        assert!(apply_unlock(&mut unlock_state, &food_preparation));
        assert!(apply_unlock(&mut unlock_state, &food_preservation));
        assert!(is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("dry_fish")
        ));
    }

    #[test]
    fn grain_preparation_requires_food_preparation_and_unlocks_the_full_grain_chain() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let mut unlock_state = SettlementUnlockState::default();
        let food_preparation = unlock("food_preparation");
        let grain_preparation = unlock("grain_preparation");

        for authored_recipe in ["thresh_barley_sheaves", "cook_barley_porridge"] {
            assert!(
                !is_recipe_unlocked(&recipe_catalog, &unlock_state, recipe(authored_recipe)),
                "{authored_recipe} should stay locked before food and grain preparation"
            );
        }
        assert!(!apply_unlock(&mut unlock_state, &grain_preparation));

        assert!(apply_unlock(&mut unlock_state, &food_preparation));
        assert!(is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("cook_fish")
        ));
        assert!(is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("cook_meat")
        ));
        for authored_recipe in ["thresh_barley_sheaves", "cook_barley_porridge"] {
            assert!(
                !is_recipe_unlocked(&recipe_catalog, &unlock_state, recipe(authored_recipe)),
                "{authored_recipe} should remain locked until grain preparation is unlocked"
            );
        }

        assert!(apply_unlock(&mut unlock_state, &grain_preparation));
        for authored_recipe in ["thresh_barley_sheaves", "cook_barley_porridge"] {
            assert!(
                is_recipe_unlocked(&recipe_catalog, &unlock_state, recipe(authored_recipe)),
                "{authored_recipe} should unlock once grain preparation is live"
            );
        }
    }

    #[test]
    fn durable_shelter_requires_basic_shelter_first() {
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let mut unlock_state = SettlementUnlockState::default();
        let basic_shelter = unlock("basic_shelter");
        let durable_shelter = unlock("durable_shelter");

        assert!(!apply_unlock(&mut unlock_state, &durable_shelter));
        assert!(!is_building_unlocked(
            &construction_catalog,
            &unlock_state,
            &BuildingContentId::from("hut")
        ));

        assert!(apply_unlock(&mut unlock_state, &basic_shelter));
        assert!(is_building_unlocked(
            &construction_catalog,
            &unlock_state,
            &BuildingContentId::from("tent")
        ));
        assert!(!is_building_unlocked(
            &construction_catalog,
            &unlock_state,
            &BuildingContentId::from("hut")
        ));

        assert!(apply_unlock(&mut unlock_state, &durable_shelter));
        assert!(is_building_unlocked(
            &construction_catalog,
            &unlock_state,
            &BuildingContentId::from("hut")
        ));
    }

    #[test]
    fn hunting_unlock_requires_primitive_crafting_first() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let mut unlock_state = SettlementUnlockState::default();
        let primitive_crafting = unlock("primitive_crafting");
        let hunting = unlock("hunting");

        assert!(!apply_unlock(&mut unlock_state, &hunting));
        assert!(!is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("craft_wooden_spear"),
        ));

        assert!(apply_unlock(&mut unlock_state, &primitive_crafting));
        assert!(apply_unlock(&mut unlock_state, &hunting));
        assert!(is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("craft_wooden_spear"),
        ));
    }

    #[test]
    fn stone_toolmaking_unlock_requires_primitive_crafting_first() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let mut unlock_state = SettlementUnlockState::default();
        let primitive_crafting = unlock("primitive_crafting");
        let stone_toolmaking = unlock("stone_toolmaking");

        assert!(!apply_unlock(&mut unlock_state, &stone_toolmaking));
        assert!(!is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("craft_stone_axe"),
        ));
        assert!(!is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("craft_primitive_spud"),
        ));

        assert!(apply_unlock(&mut unlock_state, &primitive_crafting));
        assert!(apply_unlock(&mut unlock_state, &stone_toolmaking));
        assert!(is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("craft_stone_axe"),
        ));
        assert!(!is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("craft_primitive_spud"),
        ));
    }

    #[test]
    fn unlock_catalog_maps_each_building_back_to_its_unlock() {
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        assert_eq!(
            construction_catalog
                .definition(&BuildingContentId::from("tent"))
                .unwrap()
                .unlock,
            Some(unlock("basic_shelter"))
        );
        assert_eq!(
            construction_catalog
                .definition(&BuildingContentId::from("hut"))
                .unwrap()
                .unlock,
            Some(unlock("durable_shelter"))
        );
        assert_eq!(
            construction_catalog
                .definition(&BuildingContentId::from("storage_hut"))
                .unwrap()
                .unlock,
            Some(unlock("storage"))
        );
        assert_eq!(
            construction_catalog
                .definition(&BuildingContentId::from("campfire"))
                .unwrap()
                .unlock,
            Some(unlock("food_preparation"))
        );
        assert_eq!(
            construction_catalog
                .definition(&BuildingContentId::from("drying_rack"))
                .unwrap()
                .unlock,
            Some(unlock("food_preservation"))
        );
        assert_eq!(
            construction_catalog
                .definition(&BuildingContentId::from("crafters_hut"))
                .unwrap()
                .unlock,
            Some(unlock("primitive_crafting"))
        );
    }

    #[test]
    fn every_building_referenced_by_an_unlock_exists_in_the_building_catalog() {
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        for definition in all_unlock_definitions() {
            for building in definition.buildings {
                construction_catalog
                    .definition(building)
                    .unwrap_or_else(|| {
                        panic!(
                            "unlock `{}` references unknown building `{}`",
                            definition.id.as_str(),
                            building.as_str()
                        )
                    });
            }
        }
    }

    #[test]
    fn every_building_in_catalog_maps_back_to_exactly_one_unlock() {
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        for kind in construction_catalog
            .entries()
            .map(|entry| entry.id().clone())
        {
            assert_eq!(
                construction_catalog.definition(&kind).unwrap().unlock,
                Some(
                    all_unlock_definitions()
                        .find(|definition| definition
                            .buildings
                            .iter()
                            .any(|building| building == &kind))
                        .map(unlock_from_definition)
                        .expect("building definitions should remain linked from unlock content")
                ),
                "building {:?} should have one explicit unlock link",
                kind,
            );
        }
    }

    #[test]
    fn shared_structure_metadata_carries_building_unlock_linkage() {
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        assert_eq!(
            construction_catalog
                .definition(&BuildingContentId::from("tent"))
                .unwrap()
                .unlock,
            Some(unlock("basic_shelter"))
        );
        assert_eq!(
            construction_catalog
                .definition(&BuildingContentId::from("hut"))
                .unwrap()
                .unlock,
            Some(unlock("durable_shelter"))
        );
        assert_eq!(
            construction_catalog
                .definition(&BuildingContentId::from("campfire"))
                .unwrap()
                .unlock,
            Some(unlock("food_preparation"))
        );
    }

    #[test]
    fn seeded_campfire_foundation_can_exist_while_food_preparation_is_still_locked() {
        let mut app = bootstrapped_gameplay_app();
        let world = app.world_mut();

        let settlement = world
            .query_filtered::<Entity, With<PlayerControlledSettlement>>()
            .single(world)
            .unwrap();
        let recipe_catalog = world.resource::<RecipeCatalog>().clone();
        let construction_catalog = world
            .resource::<crate::gameplay::construction::prelude::ConstructionCatalog>()
            .clone();
        let unlock_state = world.get::<SettlementUnlockState>(settlement).unwrap();
        assert!(unlock_state.iter().next().is_none());
        assert!(!is_building_unlocked(
            &construction_catalog,
            unlock_state,
            &crate::gameplay::construction::prelude::BuildingContentId::from("campfire")
        ));
        assert!(!is_recipe_unlocked(
            &recipe_catalog,
            unlock_state,
            recipe("cook_fish")
        ));
        assert!(!is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("craft_primitive_spud"),
        ));

        let site = world
            .query_filtered::<&ConstructionTarget, With<ConstructionSite>>()
            .single(world)
            .unwrap();
        assert_eq!(
            *site,
            ConstructionTarget(
                crate::gameplay::construction::prelude::BuildingContentId::from("campfire")
            )
        );
    }

    #[test]
    fn cultivation_unlock_requires_grain_preparation_and_stone_toolmaking() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let resource_catalog = crate::prelude::test_resource_catalog();
        let crop_catalog = CropCatalog::load_from_assets(&resource_catalog).unwrap();
        let barley = crop_catalog.resolve("barley").unwrap();
        let mut unlock_state = SettlementUnlockState::default();
        let food_preparation = unlock("food_preparation");
        let grain_preparation = unlock("grain_preparation");
        let primitive_crafting = unlock("primitive_crafting");
        let stone_toolmaking = unlock("stone_toolmaking");
        let cultivation = unlock("cultivation");

        assert!(!apply_unlock(&mut unlock_state, &cultivation));
        assert!(!is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("craft_primitive_spud"),
        ));
        assert!(!is_crop_unlocked(&crop_catalog, &unlock_state, barley));

        assert!(apply_unlock(&mut unlock_state, &food_preparation));
        assert!(apply_unlock(&mut unlock_state, &grain_preparation));
        assert!(!apply_unlock(&mut unlock_state, &cultivation));
        assert!(!is_crop_unlocked(&crop_catalog, &unlock_state, barley));

        assert!(apply_unlock(&mut unlock_state, &primitive_crafting));
        assert!(apply_unlock(&mut unlock_state, &stone_toolmaking));
        assert!(apply_unlock(&mut unlock_state, &cultivation));
        assert!(is_recipe_unlocked(
            &recipe_catalog,
            &unlock_state,
            recipe("craft_primitive_spud"),
        ));
        assert!(is_crop_unlocked(&crop_catalog, &unlock_state, barley));
    }
}
