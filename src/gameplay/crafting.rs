use bevy::asset::{AssetPlugin, io::file::FileAssetReader};
use serde::{Deserialize, Serialize};
use strum::{EnumString, IntoStaticStr};

use crate::gameplay::catalog::ensure_gameplay_catalog_plugin;
use crate::gameplay::construction::runtime::capabilities::workstation_capability_id;
#[cfg(test)]
use crate::gameplay::construction::workstation::{
    UnattendedRecipeProcess, WorkstationWorkbench, WorkstationWorkbenchLifecycle,
};
#[cfg(test)]
use crate::gameplay::world::GameplayClockPolicy;
use crate::prelude::*;

mod activity_observers;
mod food_chain;

const RECIPE_CATALOG_ASSET_PATH: &str = "data/economy/recipes.ron";

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum CraftingFixedSet {
    UnattendedTimers,
}

pub struct CraftingPlugin;

impl Plugin for CraftingPlugin {
    fn build(&self, app: &mut App) {
        ensure_gameplay_catalog_plugin(app);
        activity_observers::register_activity_observers(app);
        app.configure_sets(
            FixedUpdate,
            CraftingFixedSet::UnattendedTimers
                .after(GameplaySimulationSet::Construction)
                .before(GameplaySimulationSet::Settlement),
        );
        app.add_systems(
            FixedUpdate,
            activity_observers::advance_unattended_recipe_process_timers
                .in_set(CraftingFixedSet::UnattendedTimers),
        );
    }
}

pub use activity_observers::{perform_recipe_at_workstation, perform_recipe_portably};
pub use food_chain::{
    FoodChainOutputKind, FoodRecipeChainBlockerKind, FoodRecipeChainPlan, FoodRecipeChainPlanner,
    MAX_RECIPE_CHAIN_DEPTH, is_food_processing_input,
};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, IntoStaticStr, Reflect, Serialize, Deserialize,
)]
#[reflect(Serialize, Deserialize)]
pub enum RecipeExecutionContext {
    Workstation,
    Portable,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Deserialize, EnumString)]
#[strum(serialize_all = "snake_case")]
pub enum WorkstationRecipeExecutionMode {
    #[default]
    Attended,
    Unattended,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Reflect, Serialize, Deserialize,
)]
#[reflect(Serialize, Deserialize)]
pub struct RecipeId(pub usize);

impl RecipeId {
    pub const fn raw(self) -> usize {
        self.0
    }

    pub fn definition(self, recipe_catalog: &RecipeCatalog) -> &'static RecipeDefinition {
        recipe_catalog.definition(self)
    }

    pub fn key(self, recipe_catalog: &RecipeCatalog) -> &'static str {
        recipe_catalog.key(self)
    }
}

#[cfg(test)]
pub const COOK_FISH: RecipeId = RecipeId(0);
#[cfg(test)]
pub const COOK_MEAT: RecipeId = RecipeId(1);
#[cfg(test)]
pub const THRESH_BARLEY_SHEAVES: RecipeId = RecipeId(2);
#[cfg(test)]
pub const COOK_BARLEY_PORRIDGE: RecipeId = RecipeId(3);
#[cfg(test)]
pub const DRY_FISH: RecipeId = RecipeId(4);
#[cfg(test)]
pub const DRY_MEAT: RecipeId = RecipeId(5);
#[cfg(test)]
pub const CRAFT_WOODEN_HARPOON: RecipeId = RecipeId(6);
#[cfg(test)]
pub const CRAFT_PRIMITIVE_KNIFE: RecipeId = RecipeId(7);
#[cfg(test)]
pub const CRAFT_WOODEN_SPEAR: RecipeId = RecipeId(8);
#[cfg(test)]
pub const CRAFT_STONE_AXE: RecipeId = RecipeId(9);
#[cfg(test)]
pub const CRAFT_PRIMITIVE_SPUD: RecipeId = RecipeId(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceAmount {
    pub resource: ResourceId,
    pub amount: u32,
}

impl ResourceAmount {
    pub const fn new(resource: ResourceId, amount: u32) -> Self {
        Self { resource, amount }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeDefinition {
    pub label: &'static str,
    pub compact_label: &'static str,
    pub unlock: Option<Unlock>,
    pub workstation_routes: &'static [WorkstationRouteId],
    pub workstation_execution_mode: WorkstationRecipeExecutionMode,
    unattended_start_work_duration: Option<GameTimeDuration>,
    unattended_unload_work_duration: Option<GameTimeDuration>,
    pub inputs: &'static [ResourceAmount],
    pub outputs: &'static [ResourceAmount],
    pub work_duration: GameTimeDuration,
    pub portable_work_duration: Option<GameTimeDuration>,
}

impl RecipeDefinition {
    fn default_unattended_start_work_duration() -> GameTimeDuration {
        GameTimeDuration::from_hours_f32(0.25)
    }

    fn default_unattended_unload_work_duration() -> GameTimeDuration {
        GameTimeDuration::from_hours_f32(0.25)
    }

    pub const fn supports_execution_context(&self, context: RecipeExecutionContext) -> bool {
        match context {
            RecipeExecutionContext::Workstation => !self.workstation_routes.is_empty(),
            RecipeExecutionContext::Portable => self.portable_work_duration.is_some(),
        }
    }

    pub const fn work_duration_for(
        &self,
        context: RecipeExecutionContext,
    ) -> Option<GameTimeDuration> {
        match context {
            RecipeExecutionContext::Workstation => {
                if self.supports_execution_context(context) {
                    Some(self.work_duration)
                } else {
                    None
                }
            }
            RecipeExecutionContext::Portable => self.portable_work_duration,
        }
    }

    pub const fn workstation_execution_mode(&self) -> WorkstationRecipeExecutionMode {
        self.workstation_execution_mode
    }

    pub fn unattended_passive_work_duration(&self) -> Option<GameTimeDuration> {
        (self.workstation_execution_mode == WorkstationRecipeExecutionMode::Unattended
            && self.supports_execution_context(RecipeExecutionContext::Workstation))
        .then_some(self.work_duration)
    }

    pub fn unattended_start_work_duration(&self) -> Option<GameTimeDuration> {
        self.unattended_passive_work_duration().map(|_| {
            self.unattended_start_work_duration
                .unwrap_or_else(Self::default_unattended_start_work_duration)
        })
    }

    pub fn unattended_unload_work_duration(&self) -> Option<GameTimeDuration> {
        self.unattended_passive_work_duration().map(|_| {
            self.unattended_unload_work_duration
                .unwrap_or_else(Self::default_unattended_unload_work_duration)
        })
    }
}

pub fn recipe_duration_work_amount(
    duration: GameTimeDuration,
    game_time_config: &GameTimeConfig,
) -> u16 {
    duration.to_fixed_steps(game_time_config)
}

pub fn recipe_execution_work_amount(
    recipe: &RecipeDefinition,
    execution_context: RecipeExecutionContext,
    game_time_config: &GameTimeConfig,
) -> Option<u16> {
    recipe
        .work_duration_for(execution_context)
        .map(|duration| recipe_duration_work_amount(duration, game_time_config))
}

pub fn unattended_start_work_amount(
    recipe: &RecipeDefinition,
    game_time_config: &GameTimeConfig,
) -> Option<u16> {
    recipe
        .unattended_start_work_duration()
        .map(|duration| recipe_duration_work_amount(duration, game_time_config))
}

pub fn unattended_unload_work_amount(
    recipe: &RecipeDefinition,
    game_time_config: &GameTimeConfig,
) -> Option<u16> {
    recipe
        .unattended_unload_work_duration()
        .map(|duration| recipe_duration_work_amount(duration, game_time_config))
}

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct RecipeCatalog {
    ids: Box<[RecipeId]>,
    keys: Box<[&'static str]>,
    definitions: Box<[&'static RecipeDefinition]>,
    by_id: HashMap<&'static str, RecipeId>,
    workstation_input_demands: HashMap<WorkstationRouteId, HashMap<ResourceId, u32>>,
}

impl RecipeCatalog {
    pub fn load_from_assets(
        resource_catalog: &ResourceCatalog,
    ) -> Result<Self, RecipeCatalogLoadError> {
        let asset = load_recipe_ron_from_assets::<RecipeCatalogAsset>(RECIPE_CATALOG_ASSET_PATH)?;
        Self::from_asset(asset, resource_catalog)
    }

    pub fn definition(&self, recipe: RecipeId) -> &'static RecipeDefinition {
        self.definitions[self.index_of(recipe)]
    }

    pub fn recipe_definition(&self, recipe: RecipeId) -> Option<&'static RecipeDefinition> {
        self.definitions.get(recipe.raw()).copied()
    }

    pub fn recipe_key(&self, recipe: RecipeId) -> Option<&'static str> {
        self.keys.get(recipe.raw()).copied()
    }

    pub fn recipe_label(&self, recipe: RecipeId) -> Option<&'static str> {
        self.recipe_definition(recipe)
            .map(|definition| definition.label)
    }

    pub fn recipe_compact_label(&self, recipe: RecipeId) -> Option<&'static str> {
        self.recipe_definition(recipe)
            .map(|definition| definition.compact_label)
    }

    pub fn display_key(&self, recipe: RecipeId) -> String {
        self.recipe_key(recipe)
            .map(str::to_string)
            .unwrap_or_else(|| format!("unknown recipe {}", recipe.raw()))
    }

    pub fn key(&self, recipe: RecipeId) -> &'static str {
        self.recipe_key(recipe).unwrap_or_else(|| {
            panic!(
                "unknown recipe id {:?}; resolve ids through the active RecipeCatalog",
                recipe
            )
        })
    }

    pub fn label(&self, recipe: RecipeId) -> &'static str {
        self.recipe_label(recipe).unwrap_or_else(|| {
            panic!(
                "unknown recipe id {:?}; resolve ids through the active RecipeCatalog",
                recipe
            )
        })
    }

    pub fn compact_label(&self, recipe: RecipeId) -> &'static str {
        self.recipe_compact_label(recipe).unwrap_or_else(|| {
            panic!(
                "unknown recipe id {:?}; resolve ids through the active RecipeCatalog",
                recipe
            )
        })
    }

    pub fn resolve(&self, id: &str) -> Result<RecipeId, String> {
        self.by_id
            .get(id)
            .copied()
            .ok_or_else(|| format!("Unknown recipe id: {id}"))
    }

    pub fn iter(&self) -> impl Iterator<Item = RecipeId> {
        self.ids.iter().copied()
    }

    pub fn entries(&self) -> impl Iterator<Item = (RecipeId, &'static RecipeDefinition)> + '_ {
        self.iter().zip(self.definitions.iter().copied())
    }

    pub fn authored_ids(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.keys.iter().copied()
    }

    pub fn supports_workstation_route(&self, route: &WorkstationRouteId) -> bool {
        self.definitions.iter().any(|definition| {
            definition
                .workstation_routes
                .iter()
                .any(|candidate| candidate == route)
        })
    }

    /// Returns the maximum single-recipe input amount authored for this route/resource pair.
    pub fn workstation_input_demand(
        &self,
        route: &WorkstationRouteId,
        resource: ResourceId,
    ) -> Option<u32> {
        self.workstation_input_demands
            .get(route)?
            .get(&resource)
            .copied()
    }

    pub(crate) fn from_asset(
        asset: RecipeCatalogAsset,
        resource_catalog: &ResourceCatalog,
    ) -> Result<Self, RecipeCatalogLoadError> {
        let mut seen_ids = HashSet::with_capacity(asset.recipes.len());
        let mut ids = Vec::with_capacity(asset.recipes.len());
        let mut keys = Vec::with_capacity(asset.recipes.len());
        let mut definitions = Vec::with_capacity(asset.recipes.len());
        let mut by_id = HashMap::with_capacity(asset.recipes.len());
        let mut workstation_input_demands = HashMap::new();

        for authored in asset.recipes {
            if !seen_ids.insert(authored.id.clone()) {
                return Err(RecipeCatalogLoadError::DuplicateId {
                    id: authored.id.into_boxed_str(),
                });
            }

            let key = leak_string(authored.id.clone());
            let recipe = RecipeId(ids.len());

            let definition = authored
                .into_definition(resource_catalog)
                .map_err(|error| RecipeCatalogLoadError::InvalidDefinition {
                    id: key,
                    reason: error.into_boxed_str(),
                })?;
            record_workstation_input_demands(&mut workstation_input_demands, &definition);
            let definition: &'static RecipeDefinition = Box::leak(Box::new(definition));

            ids.push(recipe);
            keys.push(key);
            definitions.push(definition);
            by_id.insert(key, recipe);
        }

        Ok(Self {
            ids: ids.into_boxed_slice(),
            keys: keys.into_boxed_slice(),
            definitions: definitions.into_boxed_slice(),
            by_id,
            workstation_input_demands,
        })
    }

    fn index_of(&self, recipe: RecipeId) -> usize {
        let index = recipe.raw();
        if index >= self.ids.len() {
            panic!(
                "unknown recipe id {:?}; resolve ids through the active RecipeCatalog",
                recipe
            );
        }
        index
    }
}

fn record_workstation_input_demands(
    workstation_input_demands: &mut HashMap<WorkstationRouteId, HashMap<ResourceId, u32>>,
    definition: &RecipeDefinition,
) {
    for route in definition.workstation_routes {
        let route_demands = workstation_input_demands.entry(route.clone()).or_default();
        for input in definition.inputs {
            route_demands
                .entry(input.resource)
                .and_modify(|amount| *amount = (*amount).max(input.amount))
                .or_insert(input.amount);
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct RecipeCatalogAsset {
    pub(crate) recipes: Vec<AuthoredRecipeDefinitionAsset>,
}

#[derive(Debug, Deserialize, Default)]
pub(crate) struct AuthoredRecipeDefinitionAsset {
    pub(crate) id: String,
    pub(crate) label: String,
    #[serde(default)]
    pub(crate) compact_label: Option<String>,
    #[serde(default)]
    pub(crate) unlock: Option<String>,
    #[serde(default)]
    pub(crate) workstation_routes: Vec<WorkstationRouteId>,
    #[serde(default)]
    pub(crate) workstation_execution_mode: Option<WorkstationRecipeExecutionMode>,
    #[serde(default)]
    pub(crate) unattended_start_work_duration: Option<GameTimeDuration>,
    #[serde(default)]
    pub(crate) unattended_unload_work_duration: Option<GameTimeDuration>,
    #[serde(default)]
    pub(crate) inputs: Vec<AuthoredResourceAmountAsset>,
    #[serde(default)]
    pub(crate) outputs: Vec<AuthoredResourceAmountAsset>,
    pub(crate) work_duration: GameTimeDuration,
    #[serde(default)]
    pub(crate) portable_work_duration: Option<GameTimeDuration>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct AuthoredResourceAmountAsset {
    pub(crate) resource: String,
    pub(crate) amount: u32,
}

impl AuthoredRecipeDefinitionAsset {
    fn into_definition(
        self,
        resource_catalog: &ResourceCatalog,
    ) -> Result<RecipeDefinition, String> {
        let label = leak_string(self.label);
        let compact_label = self.compact_label.map(leak_string).unwrap_or(label);
        let workstation_routes = resolve_authored_workstation_routes(self.workstation_routes)?;
        let workstation_execution_mode = self.workstation_execution_mode.unwrap_or_default();
        let inputs = Vec::leak(resolve_authored_amounts(self.inputs, resource_catalog)?);
        let outputs = Vec::leak(resolve_authored_amounts(self.outputs, resource_catalog)?);

        if outputs.is_empty() {
            return Err("recipes must define at least one output".to_string());
        }
        if self.work_duration.is_zero() {
            return Err("work_duration must be greater than zero".to_string());
        }
        if self
            .portable_work_duration
            .is_some_and(|duration| duration.is_zero())
        {
            return Err(
                "portable_work_duration must be greater than zero when provided".to_string(),
            );
        }
        if self
            .unattended_start_work_duration
            .is_some_and(|duration| duration.is_zero())
        {
            return Err(
                "unattended_start_work_duration must be greater than zero when provided"
                    .to_string(),
            );
        }
        if self
            .unattended_unload_work_duration
            .is_some_and(|duration| duration.is_zero())
        {
            return Err(
                "unattended_unload_work_duration must be greater than zero when provided"
                    .to_string(),
            );
        }
        if workstation_execution_mode == WorkstationRecipeExecutionMode::Unattended
            && workstation_routes.is_empty()
        {
            return Err(
                "unattended workstation execution requires at least one workstation route"
                    .to_string(),
            );
        }
        if workstation_execution_mode != WorkstationRecipeExecutionMode::Unattended
            && (self.unattended_start_work_duration.is_some()
                || self.unattended_unload_work_duration.is_some())
        {
            return Err(
                "unattended labor durations require unattended workstation execution".to_string(),
            );
        }

        Ok(RecipeDefinition {
            label,
            compact_label,
            unlock: resolve_authored_unlock(self.unlock)?,
            workstation_routes,
            workstation_execution_mode,
            unattended_start_work_duration: self.unattended_start_work_duration,
            unattended_unload_work_duration: self.unattended_unload_work_duration,
            inputs,
            outputs,
            work_duration: self.work_duration,
            portable_work_duration: self.portable_work_duration,
        })
    }
}

fn resolve_authored_amounts(
    authored_amounts: Vec<AuthoredResourceAmountAsset>,
    resource_catalog: &ResourceCatalog,
) -> Result<Vec<ResourceAmount>, String> {
    authored_amounts
        .into_iter()
        .map(|entry| {
            let resource = resource_catalog
                .resolve(&entry.resource)
                .map_err(|error| format!("unknown resource `{}`: {error}", entry.resource))?;
            Ok(ResourceAmount::new(resource, entry.amount))
        })
        .collect()
}

fn resolve_authored_unlock(authored_unlock: Option<String>) -> Result<Option<Unlock>, String> {
    authored_unlock
        .map(|unlock| default_unlock_catalog().resolve(&unlock))
        .transpose()
}

fn resolve_authored_workstation_routes(
    authored_routes: Vec<WorkstationRouteId>,
) -> Result<&'static [WorkstationRouteId], String> {
    let mut seen_routes = HashSet::with_capacity(authored_routes.len());
    let mut resolved_routes = Vec::with_capacity(authored_routes.len());

    for route in authored_routes {
        if route.as_str().trim().is_empty() {
            return Err("workstation_routes must not contain empty ids".to_string());
        }
        if !seen_routes.insert(route.clone()) {
            return Err(format!("duplicate workstation route `{route}`"));
        }
        resolved_routes.push(route);
    }

    Ok(Vec::leak(resolved_routes))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecipeCatalogLoadError {
    ReadFailed { path: Box<str>, message: Box<str> },
    ParseFailed { path: Box<str>, message: Box<str> },
    DuplicateId { id: Box<str> },
    MissingDefinition { id: &'static str },
    InvalidDefinition { id: &'static str, reason: Box<str> },
}

impl fmt::Display for RecipeCatalogLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadFailed { path, message } => {
                write!(f, "failed to read recipe catalog at {path}: {message}")
            }
            Self::ParseFailed { path, message } => {
                write!(f, "failed to parse recipe catalog at {path}: {message}")
            }
            Self::DuplicateId { id } => write!(f, "duplicate recipe id `{id}`"),
            Self::MissingDefinition { id } => {
                write!(f, "missing authored recipe definition for `{id}`")
            }
            Self::InvalidDefinition { id, reason } => {
                write!(f, "invalid authored recipe definition for `{id}`: {reason}")
            }
        }
    }
}

impl std::error::Error for RecipeCatalogLoadError {}

fn load_recipe_ron_from_assets<T: for<'de> Deserialize<'de>>(
    path: &str,
) -> Result<T, RecipeCatalogLoadError> {
    let resolved_path = FileAssetReader::get_base_path()
        .join(Path::new(&AssetPlugin::default().file_path))
        .join(path);
    let content = std::fs::read_to_string(&resolved_path).map_err(|error| {
        RecipeCatalogLoadError::ReadFailed {
            path: resolved_path.display().to_string().into_boxed_str(),
            message: error.to_string().into_boxed_str(),
        }
    })?;

    ron::from_str(&content).map_err(|error| RecipeCatalogLoadError::ParseFailed {
        path: resolved_path.display().to_string().into_boxed_str(),
        message: error.to_string().into_boxed_str(),
    })
}

fn leak_string(value: String) -> &'static str {
    Box::leak(value.into_boxed_str())
}

pub fn all_recipe_definitions(
    recipe_catalog: &RecipeCatalog,
) -> impl Iterator<Item = &'static RecipeDefinition> + '_ {
    recipe_catalog
        .entries()
        .map(|(_recipe, definition)| definition)
}

pub fn recipe_definition(
    recipe_catalog: &RecipeCatalog,
    recipe: RecipeId,
) -> Option<&'static RecipeDefinition> {
    recipe_catalog.recipe_definition(recipe)
}

pub fn recipe_label(recipe_catalog: &RecipeCatalog, recipe: RecipeId) -> &'static str {
    recipe_catalog.label(recipe)
}

pub fn recipe_compact_label(recipe_catalog: &RecipeCatalog, recipe: RecipeId) -> &'static str {
    recipe_catalog.compact_label(recipe)
}

pub fn unlock_for_recipe(recipe_catalog: &RecipeCatalog, recipe: RecipeId) -> Option<Unlock> {
    recipe_definition(recipe_catalog, recipe).and_then(|definition| definition.unlock.clone())
}

pub fn recipes_for_unlock(
    recipe_catalog: &RecipeCatalog,
    unlock: impl Into<Unlock>,
) -> impl Iterator<Item = RecipeId> + '_ {
    let unlock = unlock.into();
    recipe_catalog
        .entries()
        .filter_map(move |(recipe, definition)| {
            definition
                .unlock
                .as_ref()
                .is_some_and(|candidate| candidate == &unlock)
                .then_some(recipe)
        })
}

pub fn recipes_for_workstation<'a>(
    recipe_catalog: &'a RecipeCatalog,
    construction_catalog: &'a ConstructionCatalog,
    building: impl std::borrow::Borrow<BuildingContentId>,
) -> impl Iterator<Item = (RecipeId, &'static RecipeDefinition)> + 'a {
    let building = building.borrow().clone();
    let workstation = construction_catalog
        .definition(&building)
        .unwrap_or_else(|| panic!("missing building definition for `{building}`"))
        .try_capability(&workstation_capability_id())
        .unwrap_or_else(|error| {
            warn!(
                target: "construction",
                building = %building,
                "failed to read workstation capability for recipe lookup: {error}"
            );
            None
        });

    recipe_catalog.entries().filter(move |(_, recipe)| {
        workstation.as_ref().is_some_and(|w| {
            recipe
                .workstation_routes
                .iter()
                .any(|route| w.allowed_routes.contains(route))
        })
    })
}

pub fn workstation_supports_recipe(
    recipe_catalog: &RecipeCatalog,
    construction_catalog: &ConstructionCatalog,
    building: &BuildingContentId,
    recipe: RecipeId,
) -> bool {
    recipes_for_workstation(recipe_catalog, construction_catalog, building)
        .any(|(candidate, _)| candidate == recipe)
}

#[cfg(test)]
pub fn test_recipe_catalog() -> RecipeCatalog {
    crate::gameplay::catalog::test_gameplay_catalogs().recipe_catalog
}

#[cfg(test)]
pub fn test_recipe_id(authored_id: &str) -> RecipeId {
    test_recipe_catalog()
        .resolve(authored_id)
        .unwrap_or_else(|error| {
            panic!("expected test recipe id `{authored_id}` to resolve: {error}")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    static CWD_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

    #[derive(Clone)]
    struct ExpectedRecipeDefinition<'a> {
        label: &'static str,
        compact_label: &'static str,
        unlock: Option<Unlock>,
        workstation_routes: &'a [WorkstationRouteId],
        workstation_execution_mode: WorkstationRecipeExecutionMode,
        inputs: &'a [ResourceAmount],
        outputs: &'a [ResourceAmount],
        work_duration: GameTimeDuration,
        portable_work_duration: Option<GameTimeDuration>,
    }

    fn assert_recipe_definition_matches(
        recipe: &RecipeDefinition,
        expected: ExpectedRecipeDefinition<'_>,
    ) {
        assert_eq!(recipe.label, expected.label);
        assert_eq!(recipe.compact_label, expected.compact_label);
        assert_eq!(recipe.unlock, expected.unlock);
        assert_eq!(recipe.workstation_routes, expected.workstation_routes);
        assert_eq!(
            recipe.workstation_execution_mode,
            expected.workstation_execution_mode
        );
        assert_eq!(recipe.inputs, expected.inputs);
        assert_eq!(recipe.outputs, expected.outputs);
        assert_eq!(recipe.work_duration, expected.work_duration);
        assert_eq!(
            recipe.portable_work_duration,
            expected.portable_work_duration
        );
    }

    fn authored_recipe(authored_id: &str) -> RecipeId {
        test_recipe_id(authored_id)
    }

    fn assert_unlock_contains_recipes(
        catalog: &RecipeCatalog,
        unlock: impl Into<Unlock>,
        expected_authored_ids: &[&str],
    ) {
        let unlock = unlock.into();
        let actual = recipes_for_unlock(catalog, unlock.clone())
            .map(|recipe| catalog.key(recipe))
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

    fn workstation_recipe_keys(
        catalog: &RecipeCatalog,
        construction_catalog: &ConstructionCatalog,
        building: &str,
    ) -> Vec<&'static str> {
        recipes_for_workstation(
            catalog,
            construction_catalog,
            &BuildingContentId::from(building),
        )
        .map(|(recipe, _)| catalog.key(recipe))
        .collect()
    }

    #[test]
    fn recipe_catalog_loads_authored_recipes_from_assets() {
        let catalog = test_recipe_catalog();
        let thresh_barley = authored_recipe("thresh_barley_sheaves");
        let cook_barley = authored_recipe("cook_barley_porridge");
        let stone_axe = authored_recipe("craft_stone_axe");
        let primitive_spud = authored_recipe("craft_primitive_spud");

        assert_eq!(catalog.resolve("cook_fish"), Ok(COOK_FISH));
        assert_eq!(catalog.resolve("thresh_barley_sheaves"), Ok(thresh_barley));
        assert_eq!(catalog.resolve("cook_barley_porridge"), Ok(cook_barley));
        assert_eq!(
            catalog.resolve("craft_wooden_spear"),
            Ok(CRAFT_WOODEN_SPEAR)
        );
        assert_eq!(catalog.resolve("craft_stone_axe"), Ok(stone_axe));
        assert_eq!(catalog.resolve("craft_primitive_spud"), Ok(primitive_spud));
        assert_eq!(catalog.key(CRAFT_WOODEN_HARPOON), "craft_wooden_harpoon");
        assert_eq!(catalog.key(stone_axe), "craft_stone_axe");
        assert_eq!(catalog.key(primitive_spud), "craft_primitive_spud");

        assert_recipe_definition_matches(
            catalog.definition(COOK_FISH),
            ExpectedRecipeDefinition {
                label: "Cook Fish",
                compact_label: "Cook Fish",
                unlock: Some(FOOD_PREPARATION.into()),
                workstation_routes: &[WorkstationRouteId::from("cooking")],
                workstation_execution_mode: WorkstationRecipeExecutionMode::Attended,
                inputs: &[ResourceAmount::new(test_id("raw_fish"), 1)],
                outputs: &[ResourceAmount::new(test_id("cooked_fish"), 1)],
                work_duration: GameTimeDuration::from_hours_f32(1.25),
                portable_work_duration: None,
            },
        );
        assert_recipe_definition_matches(
            catalog.definition(thresh_barley),
            ExpectedRecipeDefinition {
                label: "Thresh Barley Sheaves",
                compact_label: "Thresh Barley",
                unlock: Some(GRAIN_PREPARATION.into()),
                workstation_routes: &[],
                workstation_execution_mode: WorkstationRecipeExecutionMode::Attended,
                inputs: &[ResourceAmount::new(test_id("barley_sheaf"), 1)],
                outputs: &[ResourceAmount::new(test_id("barley_grain"), 1)],
                work_duration: GameTimeDuration::from_hours_f32(1.25),
                portable_work_duration: Some(GameTimeDuration::from_hours_f32(1.25)),
            },
        );
        assert_recipe_definition_matches(
            catalog.definition(cook_barley),
            ExpectedRecipeDefinition {
                label: "Cook Barley Porridge",
                compact_label: "Barley Porridge",
                unlock: Some(GRAIN_PREPARATION.into()),
                workstation_routes: &[WorkstationRouteId::from("grain_cooking")],
                workstation_execution_mode: WorkstationRecipeExecutionMode::Attended,
                inputs: &[ResourceAmount::new(test_id("barley_grain"), 1)],
                outputs: &[ResourceAmount::new(test_id("barley_porridge"), 1)],
                work_duration: GameTimeDuration::from_hours_f32(1.75),
                portable_work_duration: None,
            },
        );
        assert_recipe_definition_matches(
            catalog.definition(CRAFT_WOODEN_SPEAR),
            ExpectedRecipeDefinition {
                label: "Wooden Spear",
                compact_label: "Spear",
                unlock: Some(HUNTING.into()),
                workstation_routes: &[WorkstationRouteId::from("primitive_crafting")],
                workstation_execution_mode: WorkstationRecipeExecutionMode::Attended,
                inputs: &[
                    ResourceAmount::new(test_id("sticks"), 3),
                    ResourceAmount::new(test_id("stone"), 1),
                ],
                outputs: &[ResourceAmount::new(test_id("wooden_spear"), 1)],
                work_duration: GameTimeDuration::from_hours_f32(2.8125),
                portable_work_duration: None,
            },
        );
        assert_recipe_definition_matches(
            catalog.definition(primitive_spud),
            ExpectedRecipeDefinition {
                label: "Primitive Spud",
                compact_label: "Spud",
                unlock: Some(CULTIVATION.into()),
                workstation_routes: &[WorkstationRouteId::from("primitive_crafting")],
                workstation_execution_mode: WorkstationRecipeExecutionMode::Attended,
                inputs: &[
                    ResourceAmount::new(test_id("sticks"), 2),
                    ResourceAmount::new(test_id("stone"), 1),
                ],
                outputs: &[ResourceAmount::new(test_id("primitive_spud"), 1)],
                work_duration: GameTimeDuration::from_hours_f32(2.5),
                portable_work_duration: Some(GameTimeDuration::from_hours_f32(3.4375)),
            },
        );
    }

    #[test]
    fn recipe_catalog_round_trips_every_authored_recipe_key() {
        let catalog = test_recipe_catalog();

        for authored_id in catalog.authored_ids() {
            let recipe = catalog.resolve(authored_id).unwrap_or_else(|error| {
                panic!("expected authored recipe `{authored_id}`: {error}")
            });
            assert_eq!(catalog.key(recipe), authored_id);
            assert_eq!(
                recipe_definition(&catalog, recipe),
                Some(catalog.definition(recipe))
            );
        }
    }

    #[test]
    fn crafting_plugin_initializes_recipe_catalog_resource() {
        let mut app = App::new();
        app.add_plugins(CraftingPlugin);

        let catalog = app.world().resource::<RecipeCatalog>();
        assert_eq!(catalog.label(CRAFT_PRIMITIVE_KNIFE), "Primitive Knife");
    }

    #[test]
    fn recipe_catalog_reads_from_asset_server_root_when_cwd_changes() {
        let _guard = CWD_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
        let original_dir = std::env::current_dir().unwrap();
        let temp_dir = std::env::temp_dir().join(format!(
            "gatherers2-recipe-catalog-test-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&temp_dir).unwrap();

        std::env::set_current_dir(&temp_dir).unwrap();
        let catalog = test_recipe_catalog();
        std::env::set_current_dir(original_dir).unwrap();
        std::fs::remove_dir_all(temp_dir).unwrap();

        assert_eq!(catalog.resolve("dry_meat"), Ok(authored_recipe("dry_meat")));
    }

    #[test]
    fn recipe_catalog_rejects_duplicate_ids() {
        let resource_catalog = test_resource_catalog();
        let asset = RecipeCatalogAsset {
            recipes: vec![
                AuthoredRecipeDefinitionAsset {
                    id: "cook_fish".to_string(),
                    label: "Cook Fish".to_string(),
                    compact_label: None,
                    unlock: Some("food_preparation".to_string()),
                    workstation_routes: vec![WorkstationRouteId::from("cooking")],
                    workstation_execution_mode: None,
                    inputs: vec![AuthoredResourceAmountAsset {
                        resource: "raw_fish".to_string(),
                        amount: 1,
                    }],
                    outputs: vec![AuthoredResourceAmountAsset {
                        resource: "cooked_fish".to_string(),
                        amount: 1,
                    }],
                    work_duration: GameTimeDuration::from_hours_f32(1.25),
                    portable_work_duration: None,
                    ..Default::default()
                },
                AuthoredRecipeDefinitionAsset {
                    id: "cook_fish".to_string(),
                    label: "Cook Fish Again".to_string(),
                    compact_label: None,
                    unlock: Some("food_preparation".to_string()),
                    workstation_routes: vec![WorkstationRouteId::from("cooking")],
                    workstation_execution_mode: None,
                    inputs: vec![AuthoredResourceAmountAsset {
                        resource: "raw_fish".to_string(),
                        amount: 1,
                    }],
                    outputs: vec![AuthoredResourceAmountAsset {
                        resource: "cooked_fish".to_string(),
                        amount: 1,
                    }],
                    work_duration: GameTimeDuration::from_hours_f32(1.25),
                    portable_work_duration: None,
                    ..Default::default()
                },
            ],
        };

        assert_eq!(
            RecipeCatalog::from_asset(asset, &resource_catalog),
            Err(RecipeCatalogLoadError::DuplicateId {
                id: "cook_fish".into()
            })
        );
    }

    #[test]
    fn recipe_catalog_accepts_authored_recipe_ids_without_rust_constants() {
        let resource_catalog = test_resource_catalog();
        let asset = RecipeCatalogAsset {
            recipes: vec![AuthoredRecipeDefinitionAsset {
                id: "brew_tea".to_string(),
                label: "Brew Tea".to_string(),
                compact_label: None,
                unlock: Some("food_preparation".to_string()),
                workstation_routes: vec![WorkstationRouteId::from("tea_brewing")],
                workstation_execution_mode: None,
                inputs: vec![AuthoredResourceAmountAsset {
                    resource: "berries".to_string(),
                    amount: 1,
                }],
                outputs: vec![AuthoredResourceAmountAsset {
                    resource: "berries".to_string(),
                    amount: 1,
                }],
                work_duration: GameTimeDuration::from_hours_f32(0.625),
                portable_work_duration: None,
                ..Default::default()
            }],
        };

        let catalog = RecipeCatalog::from_asset(asset, &resource_catalog).unwrap();
        let recipe = catalog.resolve("brew_tea").unwrap();

        assert_eq!(catalog.key(recipe), "brew_tea");
        assert_eq!(catalog.label(recipe), "Brew Tea");
        assert_eq!(catalog.iter().collect::<Vec<_>>(), vec![recipe]);
        assert!(catalog.supports_workstation_route(&WorkstationRouteId::from("tea_brewing")));
    }

    #[test]
    fn recipe_catalog_indexes_maximum_route_resource_input_demand() {
        let catalog = test_recipe_catalog();

        assert_eq!(
            catalog.workstation_input_demand(
                &WorkstationRouteId::from("primitive_crafting"),
                test_id("sticks"),
            ),
            Some(3)
        );
        assert_eq!(
            catalog.workstation_input_demand(
                &WorkstationRouteId::from("primitive_crafting"),
                test_id("stone"),
            ),
            Some(1)
        );
        assert_eq!(
            catalog.workstation_input_demand(
                &WorkstationRouteId::from("primitive_crafting"),
                test_id("raw_fish"),
            ),
            None
        );
    }

    #[test]
    fn recipe_catalog_uses_maximum_input_when_multiple_recipes_share_route_and_resource() {
        let resource_catalog = test_resource_catalog();
        let asset = RecipeCatalogAsset {
            recipes: vec![
                AuthoredRecipeDefinitionAsset {
                    id: "small_sticks".to_string(),
                    label: "Small Sticks".to_string(),
                    compact_label: None,
                    unlock: None,
                    workstation_routes: vec![WorkstationRouteId::from("primitive_crafting")],
                    workstation_execution_mode: None,
                    inputs: vec![AuthoredResourceAmountAsset {
                        resource: "sticks".to_string(),
                        amount: 1,
                    }],
                    outputs: vec![AuthoredResourceAmountAsset {
                        resource: "stone".to_string(),
                        amount: 1,
                    }],
                    work_duration: GameTimeDuration::from_hours_f32(1.0),
                    portable_work_duration: None,
                    ..Default::default()
                },
                AuthoredRecipeDefinitionAsset {
                    id: "large_sticks".to_string(),
                    label: "Large Sticks".to_string(),
                    compact_label: None,
                    unlock: None,
                    workstation_routes: vec![WorkstationRouteId::from("primitive_crafting")],
                    workstation_execution_mode: None,
                    inputs: vec![AuthoredResourceAmountAsset {
                        resource: "sticks".to_string(),
                        amount: 4,
                    }],
                    outputs: vec![AuthoredResourceAmountAsset {
                        resource: "berries".to_string(),
                        amount: 1,
                    }],
                    work_duration: GameTimeDuration::from_hours_f32(1.0),
                    portable_work_duration: None,
                    ..Default::default()
                },
            ],
        };
        let catalog = RecipeCatalog::from_asset(asset, &resource_catalog).unwrap();

        assert_eq!(
            catalog.workstation_input_demand(
                &WorkstationRouteId::from("primitive_crafting"),
                test_id("sticks"),
            ),
            Some(4)
        );
    }

    #[test]
    fn recipe_catalog_rejects_unknown_resources() {
        let resource_catalog = test_resource_catalog();
        let asset = RecipeCatalogAsset {
            recipes: vec![AuthoredRecipeDefinitionAsset {
                id: "cook_fish".to_string(),
                label: "Cook Fish".to_string(),
                compact_label: None,
                unlock: Some("food_preparation".to_string()),
                workstation_routes: vec![WorkstationRouteId::from("cooking")],
                workstation_execution_mode: None,
                inputs: vec![AuthoredResourceAmountAsset {
                    resource: "seaweed".to_string(),
                    amount: 1,
                }],
                outputs: vec![AuthoredResourceAmountAsset {
                    resource: "cooked_fish".to_string(),
                    amount: 1,
                }],
                work_duration: GameTimeDuration::from_hours_f32(1.25),
                portable_work_duration: None,
                ..Default::default()
            }],
        };

        assert_eq!(
            RecipeCatalog::from_asset(asset, &resource_catalog),
            Err(RecipeCatalogLoadError::InvalidDefinition {
                id: "cook_fish",
                reason: "unknown resource `seaweed`: Unknown resource id: seaweed".into(),
            })
        );
    }

    #[test]
    fn recipe_catalog_rejects_unknown_barley_recipe_outputs() {
        let resource_catalog = test_resource_catalog();
        let asset = RecipeCatalogAsset {
            recipes: vec![AuthoredRecipeDefinitionAsset {
                id: "thresh_barley_sheaves".to_string(),
                label: "Thresh Barley Sheaves".to_string(),
                compact_label: Some("Thresh Sheaves".to_string()),
                unlock: Some("grain_preparation".to_string()),
                workstation_routes: vec![],
                workstation_execution_mode: None,
                inputs: vec![AuthoredResourceAmountAsset {
                    resource: "barley_sheaf".to_string(),
                    amount: 1,
                }],
                outputs: vec![AuthoredResourceAmountAsset {
                    resource: "barley_flour".to_string(),
                    amount: 1,
                }],
                work_duration: GameTimeDuration::from_hours_f32(1.25),
                portable_work_duration: Some(GameTimeDuration::from_hours_f32(1.25)),
                ..Default::default()
            }],
        };

        assert_eq!(
            RecipeCatalog::from_asset(asset, &resource_catalog),
            Err(RecipeCatalogLoadError::InvalidDefinition {
                id: "thresh_barley_sheaves",
                reason: "unknown resource `barley_flour`: Unknown resource id: barley_flour".into(),
            })
        );
    }

    #[test]
    fn recipe_catalog_accepts_partial_authored_recipe_sets() {
        let resource_catalog = test_resource_catalog();
        let asset = RecipeCatalogAsset {
            recipes: vec![AuthoredRecipeDefinitionAsset {
                id: "cook_fish".to_string(),
                label: "Cook Fish".to_string(),
                compact_label: None,
                unlock: Some("food_preparation".to_string()),
                workstation_routes: vec![WorkstationRouteId::from("cooking")],
                workstation_execution_mode: None,
                inputs: vec![AuthoredResourceAmountAsset {
                    resource: "raw_fish".to_string(),
                    amount: 1,
                }],
                outputs: vec![AuthoredResourceAmountAsset {
                    resource: "cooked_fish".to_string(),
                    amount: 1,
                }],
                work_duration: GameTimeDuration::from_hours_f32(1.25),
                portable_work_duration: None,
                ..Default::default()
            }],
        };

        let catalog = RecipeCatalog::from_asset(asset, &resource_catalog).unwrap();

        assert_eq!(
            catalog.iter().collect::<Vec<_>>(),
            vec![test_recipe_id("cook_fish")]
        );
        assert_eq!(
            catalog.resolve("cook_fish"),
            Ok(test_recipe_id("cook_fish"))
        );
    }

    #[test]
    fn recipe_catalog_rejects_unknown_unlocks() {
        let resource_catalog = test_resource_catalog();
        let asset = RecipeCatalogAsset {
            recipes: vec![AuthoredRecipeDefinitionAsset {
                id: "cook_fish".to_string(),
                label: "Cook Fish".to_string(),
                compact_label: None,
                unlock: Some("tea_ceremony".to_string()),
                workstation_routes: vec![WorkstationRouteId::from("cooking")],
                workstation_execution_mode: None,
                inputs: vec![AuthoredResourceAmountAsset {
                    resource: "raw_fish".to_string(),
                    amount: 1,
                }],
                outputs: vec![AuthoredResourceAmountAsset {
                    resource: "cooked_fish".to_string(),
                    amount: 1,
                }],
                work_duration: GameTimeDuration::from_hours_f32(1.25),
                portable_work_duration: None,
                ..Default::default()
            }],
        };

        assert_eq!(
            RecipeCatalog::from_asset(asset, &resource_catalog),
            Err(RecipeCatalogLoadError::InvalidDefinition {
                id: "cook_fish",
                reason: "unknown unlock id `tea_ceremony`".into(),
            })
        );
    }

    #[test]
    fn validate_catalog_relationships_rejects_fresh_food_recipes_using_last_resort_inputs() {
        let resource_catalog = ResourceCatalog::from_asset(
            crate::gameplay::economy::catalog::assets::ResourceCatalogAsset {
                resources: vec![
                    crate::gameplay::economy::catalog::assets::ResourceDefinitionAsset {
                        id: "barley_sheaf".to_string(),
                        label: "Barley Sheaf".to_string(),
                        compact_label: None,
                        summary_label: None,
                        family: ResourceFamily::from_authored_key("food"),
                        concepts: vec![],
                        semantics: vec!["last_resort_edible".to_string()],
                        spoilage: None,
                        consumption: Default::default(),
                        ui: Default::default(),
                        presentation: Default::default(),
                    },
                    crate::gameplay::economy::catalog::assets::ResourceDefinitionAsset {
                        id: "barley_grain".to_string(),
                        label: "Barley Grain".to_string(),
                        compact_label: None,
                        summary_label: None,
                        family: ResourceFamily::from_authored_key("food"),
                        concepts: vec![],
                        semantics: vec![],
                        spoilage: None,
                        consumption: Default::default(),
                        ui: Default::default(),
                        presentation: Default::default(),
                    },
                    crate::gameplay::economy::catalog::assets::ResourceDefinitionAsset {
                        id: "barley_porridge".to_string(),
                        label: "Barley Porridge".to_string(),
                        compact_label: None,
                        summary_label: None,
                        family: ResourceFamily::from_authored_key("food"),
                        concepts: vec![],
                        semantics: vec!["fresh_edible".to_string()],
                        spoilage: None,
                        consumption: Default::default(),
                        ui: Default::default(),
                        presentation: Default::default(),
                    },
                ],
            },
        )
        .unwrap();
        let asset = RecipeCatalogAsset {
            recipes: vec![
                AuthoredRecipeDefinitionAsset {
                    id: "thresh_barley_sheaves".to_string(),
                    label: "Thresh Barley Sheaves".to_string(),
                    compact_label: Some("Thresh Sheaves".to_string()),
                    unlock: Some("grain_preparation".to_string()),
                    workstation_routes: vec![],
                    workstation_execution_mode: None,
                    inputs: vec![AuthoredResourceAmountAsset {
                        resource: "barley_sheaf".to_string(),
                        amount: 1,
                    }],
                    outputs: vec![AuthoredResourceAmountAsset {
                        resource: "barley_grain".to_string(),
                        amount: 1,
                    }],
                    work_duration: GameTimeDuration::from_hours_f32(1.25),
                    portable_work_duration: Some(GameTimeDuration::from_hours_f32(1.25)),
                    ..Default::default()
                },
                AuthoredRecipeDefinitionAsset {
                    id: "cook_barley_porridge".to_string(),
                    label: "Cook Barley Porridge".to_string(),
                    compact_label: Some("Barley Porridge".to_string()),
                    unlock: Some("grain_preparation".to_string()),
                    workstation_routes: vec![WorkstationRouteId::from("grain_cooking")],
                    workstation_execution_mode: None,
                    inputs: vec![AuthoredResourceAmountAsset {
                        resource: "barley_sheaf".to_string(),
                        amount: 1,
                    }],
                    outputs: vec![AuthoredResourceAmountAsset {
                        resource: "barley_porridge".to_string(),
                        amount: 1,
                    }],
                    work_duration: GameTimeDuration::from_hours_f32(1.75),
                    portable_work_duration: None,
                    ..Default::default()
                },
            ],
        };
        let recipe_catalog = RecipeCatalog::from_asset(asset, &resource_catalog).unwrap();

        assert_eq!(
            validate_catalog_relationships(&resource_catalog, &recipe_catalog,),
            Err(CatalogLoadError::InvalidDefinition {
                id: "cook_barley_porridge".into(),
                reason: "fresh edible recipes must not consume last-resort edible inputs".into(),
            })
        );
    }

    #[test]
    fn recipe_catalog_exposes_recipe_unlock_membership_from_authored_metadata() {
        let catalog = test_recipe_catalog();

        assert_unlock_contains_recipes(&catalog, FOOD_PREPARATION, &["cook_fish", "cook_meat"]);
        assert_unlock_contains_recipes(
            &catalog,
            GRAIN_PREPARATION,
            &["thresh_barley_sheaves", "cook_barley_porridge"],
        );
        assert_unlock_contains_recipes(&catalog, FOOD_PRESERVATION, &["dry_fish", "dry_meat"]);
        assert_unlock_contains_recipes(
            &catalog,
            PRIMITIVE_CRAFTING,
            &["craft_wooden_harpoon", "craft_primitive_knife"],
        );
        assert_unlock_contains_recipes(&catalog, HUNTING, &["craft_wooden_spear"]);
        assert_unlock_contains_recipes(&catalog, STONE_TOOLMAKING, &["craft_stone_axe"]);
        assert_unlock_contains_recipes(&catalog, CULTIVATION, &["craft_primitive_spud"]);
    }

    #[test]
    fn recipe_catalog_marks_harpoons_and_knives_as_portable_primitive_recipes() {
        let catalog = test_recipe_catalog();
        let harpoon = catalog.definition(CRAFT_WOODEN_HARPOON);
        let knife = catalog.definition(CRAFT_PRIMITIVE_KNIFE);

        assert_eq!(
            harpoon.workstation_execution_mode(),
            WorkstationRecipeExecutionMode::Attended
        );
        assert!(harpoon.supports_execution_context(RecipeExecutionContext::Workstation));
        assert!(harpoon.supports_execution_context(RecipeExecutionContext::Portable));
        assert_eq!(
            harpoon.work_duration_for(RecipeExecutionContext::Portable),
            Some(GameTimeDuration::from_hours_f32(3.75))
        );
        assert_eq!(
            knife.workstation_execution_mode(),
            WorkstationRecipeExecutionMode::Attended
        );
        assert!(knife.supports_execution_context(RecipeExecutionContext::Workstation));
        assert!(knife.supports_execution_context(RecipeExecutionContext::Portable));
        assert_eq!(
            knife.work_duration_for(RecipeExecutionContext::Portable),
            Some(GameTimeDuration::from_hours_f32(3.125))
        );
    }

    #[test]
    fn primitive_spud_recipe_supports_portable_and_workstation_execution() {
        let catalog = test_recipe_catalog();
        let spud = catalog.definition(CRAFT_PRIMITIVE_SPUD);

        assert!(spud.supports_execution_context(RecipeExecutionContext::Workstation));
        assert!(spud.supports_execution_context(RecipeExecutionContext::Portable));
        assert_eq!(
            spud.work_duration_for(RecipeExecutionContext::Portable),
            Some(GameTimeDuration::from_hours_f32(3.4375))
        );
    }

    #[test]
    fn recipe_catalog_marks_threshing_as_portable_without_workstation_routes() {
        let catalog = test_recipe_catalog();
        let thresh = catalog.definition(THRESH_BARLEY_SHEAVES);

        assert!(!thresh.supports_execution_context(RecipeExecutionContext::Workstation));
        assert!(thresh.supports_execution_context(RecipeExecutionContext::Portable));
        assert_eq!(thresh.workstation_routes, &[]);
        assert_eq!(
            thresh.work_duration_for(RecipeExecutionContext::Portable),
            Some(GameTimeDuration::from_hours_f32(1.25))
        );
    }

    #[test]
    fn grain_recipe_catalog_preserves_sheaf_grain_porridge_chain() {
        let catalog = test_recipe_catalog();
        let resources = test_resource_catalog();
        let barley_sheaf = resources.resolve("barley_sheaf").unwrap();
        let barley_grain = resources.resolve("barley_grain").unwrap();
        let barley_porridge = resources.resolve("barley_porridge").unwrap();
        let thresh = catalog.definition(THRESH_BARLEY_SHEAVES);
        let cook = catalog.definition(COOK_BARLEY_PORRIDGE);

        assert_eq!(thresh.inputs, [ResourceAmount::new(barley_sheaf, 1)]);
        assert_eq!(thresh.outputs, [ResourceAmount::new(barley_grain, 1)]);
        assert_eq!(cook.inputs, [ResourceAmount::new(barley_grain, 1)]);
        assert_eq!(cook.outputs, [ResourceAmount::new(barley_porridge, 1)]);
    }

    #[test]
    fn cook_barley_porridge_does_not_consume_last_resort_edible_inputs() {
        let catalog = test_recipe_catalog();
        let resources = test_resource_catalog();
        let last_resort_edible = ResourceSemanticId::from_authored_key("last_resort_edible");
        let cook = catalog.definition(COOK_BARLEY_PORRIDGE);

        assert!(
            cook.inputs
                .iter()
                .all(|input| !resources.has_semantic(input.resource, last_resort_edible))
        );
    }

    #[test]
    fn grain_recipe_catalog_keeps_threshing_portable_and_porridge_workstation_backed() {
        let catalog = test_recipe_catalog();
        let thresh = catalog.definition(THRESH_BARLEY_SHEAVES);
        let cook = catalog.definition(COOK_BARLEY_PORRIDGE);

        assert_eq!(
            cook.workstation_execution_mode(),
            WorkstationRecipeExecutionMode::Attended
        );
        assert!(thresh.supports_execution_context(RecipeExecutionContext::Portable));
        assert!(!thresh.supports_execution_context(RecipeExecutionContext::Workstation));
        assert!(!cook.supports_execution_context(RecipeExecutionContext::Portable));
        assert!(cook.supports_execution_context(RecipeExecutionContext::Workstation));
        assert_eq!(
            cook.workstation_routes,
            &[WorkstationRouteId::from("grain_cooking")]
        );
    }

    #[test]
    fn recipes_filter_through_generic_workstation_tags() {
        let catalog = test_recipe_catalog();
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let campfire_recipes = workstation_recipe_keys(&catalog, &construction_catalog, "campfire");
        let drying_rack_recipes =
            workstation_recipe_keys(&catalog, &construction_catalog, "drying_rack");
        let crafters_hut_recipes =
            workstation_recipe_keys(&catalog, &construction_catalog, "crafters_hut");

        for authored_id in ["cook_fish", "cook_meat", "cook_barley_porridge"] {
            assert!(
                campfire_recipes.contains(&authored_id),
                "campfire should include recipe `{authored_id}`, got {:?}",
                campfire_recipes
            );
        }
        assert!(
            !campfire_recipes.contains(&"thresh_barley_sheaves"),
            "campfire should not include portable threshing, got {:?}",
            campfire_recipes
        );
        for authored_id in ["dry_fish", "dry_meat"] {
            assert!(
                drying_rack_recipes.contains(&authored_id),
                "drying rack should include recipe `{authored_id}`, got {:?}",
                drying_rack_recipes
            );
        }
        for authored_id in [
            "craft_wooden_harpoon",
            "craft_primitive_knife",
            "craft_wooden_spear",
            "craft_stone_axe",
            "craft_primitive_spud",
        ] {
            assert!(
                crafters_hut_recipes.contains(&authored_id),
                "crafter's hut should include recipe `{authored_id}`, got {:?}",
                crafters_hut_recipes
            );
        }
        assert!(
            recipes_for_workstation(
                &catalog,
                &construction_catalog,
                &BuildingContentId::from("hut")
            )
            .next()
            .is_none()
        );
    }
}

#[test]
fn recipe_catalog_defaults_omitted_workstation_execution_mode_to_attended() {
    let catalog = test_recipe_catalog();

    assert_eq!(
        catalog.definition(COOK_FISH).workstation_execution_mode(),
        WorkstationRecipeExecutionMode::Attended
    );
}

#[test]
fn recipe_catalog_marks_drying_recipes_as_unattended() {
    let catalog = test_recipe_catalog();

    assert_eq!(
        catalog.definition(DRY_FISH).workstation_execution_mode(),
        WorkstationRecipeExecutionMode::Unattended
    );
    assert_eq!(
        catalog.definition(DRY_MEAT).workstation_execution_mode(),
        WorkstationRecipeExecutionMode::Unattended
    );
}

#[test]
fn recipe_catalog_accepts_explicit_workstation_execution_modes() {
    let resource_catalog = test_resource_catalog();
    let asset = RecipeCatalogAsset {
        recipes: vec![
            AuthoredRecipeDefinitionAsset {
                id: "brew_tea".to_string(),
                label: "Brew Tea".to_string(),
                compact_label: None,
                unlock: Some("food_preparation".to_string()),
                workstation_routes: vec![WorkstationRouteId::from("tea_brewing")],
                workstation_execution_mode: Some(WorkstationRecipeExecutionMode::Attended),
                inputs: vec![AuthoredResourceAmountAsset {
                    resource: "berries".to_string(),
                    amount: 1,
                }],
                outputs: vec![AuthoredResourceAmountAsset {
                    resource: "berries".to_string(),
                    amount: 1,
                }],
                work_duration: GameTimeDuration::from_hours_f32(0.625),
                portable_work_duration: None,
                ..Default::default()
            },
            AuthoredRecipeDefinitionAsset {
                id: "cure_berries".to_string(),
                label: "Cure Berries".to_string(),
                compact_label: None,
                unlock: Some("food_preservation".to_string()),
                workstation_routes: vec![WorkstationRouteId::from("tea_brewing")],
                workstation_execution_mode: Some(WorkstationRecipeExecutionMode::Unattended),
                inputs: vec![AuthoredResourceAmountAsset {
                    resource: "berries".to_string(),
                    amount: 1,
                }],
                outputs: vec![AuthoredResourceAmountAsset {
                    resource: "berries".to_string(),
                    amount: 1,
                }],
                work_duration: GameTimeDuration::from_hours_f32(0.625),
                portable_work_duration: None,
                ..Default::default()
            },
        ],
    };

    let catalog = RecipeCatalog::from_asset(asset, &resource_catalog).unwrap();

    assert_eq!(
        catalog
            .resolve("brew_tea")
            .unwrap()
            .definition(&catalog)
            .workstation_execution_mode(),
        WorkstationRecipeExecutionMode::Attended
    );
    assert_eq!(
        catalog
            .resolve("cure_berries")
            .unwrap()
            .definition(&catalog)
            .workstation_execution_mode(),
        WorkstationRecipeExecutionMode::Unattended
    );
}

#[test]
fn recipe_catalog_rejects_unattended_execution_without_workstation_routes() {
    let resource_catalog = test_resource_catalog();
    let asset = RecipeCatalogAsset {
        recipes: vec![AuthoredRecipeDefinitionAsset {
            id: "thresh_barley_sheaves".to_string(),
            label: "Thresh Barley Sheaves".to_string(),
            compact_label: Some("Thresh Sheaves".to_string()),
            unlock: Some("grain_preparation".to_string()),
            workstation_routes: vec![],
            workstation_execution_mode: Some(WorkstationRecipeExecutionMode::Unattended),
            inputs: vec![AuthoredResourceAmountAsset {
                resource: "barley_sheaf".to_string(),
                amount: 1,
            }],
            outputs: vec![AuthoredResourceAmountAsset {
                resource: "barley_grain".to_string(),
                amount: 1,
            }],
            work_duration: GameTimeDuration::from_hours_f32(1.25),
            portable_work_duration: Some(GameTimeDuration::from_hours_f32(1.25)),
            ..Default::default()
        }],
    };

    assert_eq!(
        RecipeCatalog::from_asset(asset, &resource_catalog),
        Err(RecipeCatalogLoadError::InvalidDefinition {
            id: "thresh_barley_sheaves",
            reason: "unattended workstation execution requires at least one workstation route"
                .into(),
        })
    );
}

#[test]
fn unattended_recipe_default_labor_durations_remain_small_nonzero_steps() {
    let resource_catalog = test_resource_catalog();
    let catalog = RecipeCatalog::from_asset(
        RecipeCatalogAsset {
            recipes: vec![AuthoredRecipeDefinitionAsset {
                id: "air_cure_fish".to_string(),
                label: "Air Cure Fish".to_string(),
                unlock: Some("food_preservation".to_string()),
                workstation_routes: vec![WorkstationRouteId::from("food_preservation")],
                workstation_execution_mode: Some(WorkstationRecipeExecutionMode::Unattended),
                inputs: vec![AuthoredResourceAmountAsset {
                    resource: "raw_fish".to_string(),
                    amount: 1,
                }],
                outputs: vec![AuthoredResourceAmountAsset {
                    resource: "dried_fish".to_string(),
                    amount: 1,
                }],
                work_duration: GameTimeDuration::from_hours_f32(1.75),
                ..Default::default()
            }],
        },
        &resource_catalog,
    )
    .unwrap();
    let recipe = catalog
        .resolve("air_cure_fish")
        .unwrap()
        .definition(&catalog);
    let game_time_config = GameTimeConfig::default();

    assert_eq!(
        recipe.unattended_passive_work_duration(),
        Some(GameTimeDuration::from_hours_f32(1.75))
    );
    assert_eq!(
        recipe.unattended_start_work_duration(),
        Some(GameTimeDuration::from_hours_f32(0.25))
    );
    assert_eq!(
        recipe.unattended_unload_work_duration(),
        Some(GameTimeDuration::from_hours_f32(0.25))
    );
    assert_eq!(
        unattended_start_work_amount(recipe, &game_time_config),
        recipe
            .unattended_start_work_duration()
            .map(|duration| duration.to_fixed_steps(&game_time_config))
    );
    assert_eq!(
        unattended_unload_work_amount(recipe, &game_time_config),
        recipe
            .unattended_unload_work_duration()
            .map(|duration| duration.to_fixed_steps(&game_time_config))
    );
}

#[test]
fn drying_recipe_tuning_is_slower_than_cooking_but_uses_less_active_labor() {
    let catalog = test_recipe_catalog();
    let game_time_config = GameTimeConfig::default();
    let cook_fish = catalog.definition(COOK_FISH);
    let cook_fish_work_amount = recipe_execution_work_amount(
        cook_fish,
        RecipeExecutionContext::Workstation,
        &game_time_config,
    )
    .expect("campfire cooking should have workstation labor");
    let legacy_attended_drying_baseline = GameTimeDuration::from_hours_f32(1.75);

    for recipe_id in [DRY_FISH, DRY_MEAT] {
        let recipe = catalog.definition(recipe_id);
        assert_eq!(
            recipe.unattended_passive_work_duration(),
            Some(GameTimeDuration::from_hours_f32(2.25))
        );
        assert_eq!(
            recipe.unattended_start_work_duration(),
            Some(GameTimeDuration::from_hours_f32(0.125))
        );
        assert_eq!(
            recipe.unattended_unload_work_duration(),
            Some(GameTimeDuration::from_hours_f32(0.125))
        );
        assert!(
            recipe
                .unattended_passive_work_duration()
                .expect("drying should author passive time")
                > cook_fish
                    .work_duration_for(RecipeExecutionContext::Workstation)
                    .expect("campfire cooking should author workstation time")
        );
        assert!(
            recipe
                .unattended_passive_work_duration()
                .expect("drying should author passive time")
                > legacy_attended_drying_baseline
        );
        assert!(
            unattended_start_work_amount(recipe, &game_time_config)
                .expect("drying should author start labor")
                + unattended_unload_work_amount(recipe, &game_time_config)
                    .expect("drying should author unload labor")
                < cook_fish_work_amount
        );
    }
}

#[test]
fn recipe_catalog_accepts_authored_unattended_labor_overrides() {
    let resource_catalog = test_resource_catalog();
    let asset = RecipeCatalogAsset {
        recipes: vec![AuthoredRecipeDefinitionAsset {
            id: "cure_berries".to_string(),
            label: "Cure Berries".to_string(),
            compact_label: None,
            unlock: Some("food_preservation".to_string()),
            workstation_routes: vec![WorkstationRouteId::from("tea_brewing")],
            workstation_execution_mode: Some(WorkstationRecipeExecutionMode::Unattended),
            unattended_start_work_duration: Some(GameTimeDuration::from_hours_f32(0.5)),
            unattended_unload_work_duration: Some(GameTimeDuration::from_hours_f32(0.75)),
            inputs: vec![AuthoredResourceAmountAsset {
                resource: "berries".to_string(),
                amount: 1,
            }],
            outputs: vec![AuthoredResourceAmountAsset {
                resource: "berries".to_string(),
                amount: 1,
            }],
            work_duration: GameTimeDuration::from_hours_f32(2.0),
            portable_work_duration: None,
            ..Default::default()
        }],
    };

    let catalog = RecipeCatalog::from_asset(asset, &resource_catalog).unwrap();
    let recipe = catalog
        .resolve("cure_berries")
        .unwrap()
        .definition(&catalog);

    assert_eq!(
        recipe.unattended_passive_work_duration(),
        Some(GameTimeDuration::from_hours_f32(2.0))
    );
    assert_eq!(
        recipe.unattended_start_work_duration(),
        Some(GameTimeDuration::from_hours_f32(0.5))
    );
    assert_eq!(
        recipe.unattended_unload_work_duration(),
        Some(GameTimeDuration::from_hours_f32(0.75))
    );
}

#[test]
fn recipe_catalog_rejects_zero_unattended_labor_durations() {
    let resource_catalog = test_resource_catalog();
    let asset = RecipeCatalogAsset {
        recipes: vec![AuthoredRecipeDefinitionAsset {
            id: "cure_berries".to_string(),
            label: "Cure Berries".to_string(),
            compact_label: None,
            unlock: Some("food_preservation".to_string()),
            workstation_routes: vec![WorkstationRouteId::from("tea_brewing")],
            workstation_execution_mode: Some(WorkstationRecipeExecutionMode::Unattended),
            unattended_start_work_duration: Some(GameTimeDuration::default()),
            inputs: vec![AuthoredResourceAmountAsset {
                resource: "berries".to_string(),
                amount: 1,
            }],
            outputs: vec![AuthoredResourceAmountAsset {
                resource: "berries".to_string(),
                amount: 1,
            }],
            work_duration: GameTimeDuration::from_hours_f32(2.0),
            portable_work_duration: None,
            ..Default::default()
        }],
    };

    assert_eq!(
        RecipeCatalog::from_asset(asset, &resource_catalog),
        Err(RecipeCatalogLoadError::InvalidDefinition {
            id: "cure_berries",
            reason: "unattended_start_work_duration must be greater than zero when provided".into(),
        })
    );
}

#[test]
fn recipe_catalog_rejects_unattended_labor_overrides_for_attended_recipes() {
    let resource_catalog = test_resource_catalog();
    let asset = RecipeCatalogAsset {
        recipes: vec![AuthoredRecipeDefinitionAsset {
            id: "brew_tea".to_string(),
            label: "Brew Tea".to_string(),
            compact_label: None,
            unlock: Some("food_preparation".to_string()),
            workstation_routes: vec![WorkstationRouteId::from("tea_brewing")],
            workstation_execution_mode: Some(WorkstationRecipeExecutionMode::Attended),
            unattended_start_work_duration: Some(GameTimeDuration::from_hours_f32(0.5)),
            inputs: vec![AuthoredResourceAmountAsset {
                resource: "berries".to_string(),
                amount: 1,
            }],
            outputs: vec![AuthoredResourceAmountAsset {
                resource: "berries".to_string(),
                amount: 1,
            }],
            work_duration: GameTimeDuration::from_hours_f32(0.625),
            portable_work_duration: None,
            ..Default::default()
        }],
    };

    assert_eq!(
        RecipeCatalog::from_asset(asset, &resource_catalog),
        Err(RecipeCatalogLoadError::InvalidDefinition {
            id: "brew_tea",
            reason: "unattended labor durations require unattended workstation execution".into(),
        })
    );
}

#[cfg(test)]
fn unattended_timer_test_app() -> App {
    let mut app = App::new();
    app.init_resource::<bevy::time::Time<bevy::time::Fixed>>();
    app.insert_resource(GameTime::default());
    app.insert_resource(GameTimeConfig::default());
    app.insert_resource(test_resource_catalog());
    app.insert_resource(test_economy_tuning());
    app.world_mut()
        .resource_mut::<bevy::time::Time<bevy::time::Fixed>>()
        .set_timestep(GameplayClockPolicy::FIXED_TIMESTEP);
    app.add_systems(
        FixedUpdate,
        activity_observers::advance_unattended_recipe_process_timers,
    );
    app
}

#[cfg(test)]
fn run_unattended_timer_fixed_steps(app: &mut App, steps: usize) {
    for _ in 0..steps {
        let delta = app
            .world()
            .resource::<bevy::time::Time<bevy::time::Fixed>>()
            .timestep();
        let game_delta = {
            let config = *app.world().resource::<GameTimeConfig>();
            GameTimeDuration::from_real_duration(delta, &config)
        };
        app.world_mut()
            .resource_mut::<bevy::time::Time<bevy::time::Fixed>>()
            .advance_by(delta);
        let current_time = *app.world().resource::<GameTime>();
        app.world_mut()
            .insert_resource(current_time.advance_by_duration(game_delta));
        app.world_mut().run_schedule(FixedUpdate);
    }
}

#[test]
fn unattended_process_timers_advance_across_fixed_steps_without_assigned_worker() {
    let mut app = unattended_timer_test_app();
    let config = *app.world().resource::<GameTimeConfig>();
    let workbench = app
        .world_mut()
        .spawn((
            WorkstationWorkbench,
            WorkstationWorkbenchLifecycle::PassiveProcessing,
            UnattendedRecipeProcess::from_duration(
                DRY_FISH,
                GameTimeDuration::from_fixed_steps(4, &config),
                [ResourceAmount::new(test_id("dried_fish"), 1)],
            ),
            crate::gameplay::construction::workstation::WorkstationWorkbenchOwner(
                Entity::from_bits(70),
            ),
        ))
        .id();

    run_unattended_timer_fixed_steps(&mut app, 2);
    let process = app
        .world()
        .entity(workbench)
        .get::<UnattendedRecipeProcess>()
        .unwrap();
    assert_eq!(
        process.timer.accumulated(),
        GameTimeDuration::from_fixed_steps(2, &config)
    );
    assert!(!process.timer.is_complete());
}

#[test]
fn unattended_process_timer_system_only_ticks_passive_processing_workbenches() {
    let mut app = unattended_timer_test_app();
    let config = *app.world().resource::<GameTimeConfig>();
    let required = GameTimeDuration::from_fixed_steps(2, &config);
    let expected_outputs = [ResourceAmount::new(test_id("dried_fish"), 1)];
    let passive = app
        .world_mut()
        .spawn((
            WorkstationWorkbench,
            WorkstationWorkbenchLifecycle::PassiveProcessing,
            UnattendedRecipeProcess::from_duration(DRY_FISH, required, expected_outputs),
            crate::gameplay::construction::workstation::WorkstationWorkbenchOwner(
                Entity::from_bits(71),
            ),
        ))
        .id();
    let frozen_workbenches = [
        WorkstationWorkbenchLifecycle::Unassigned,
        WorkstationWorkbenchLifecycle::AwaitingInputs,
        WorkstationWorkbenchLifecycle::Ready,
        WorkstationWorkbenchLifecycle::Cleanup,
        WorkstationWorkbenchLifecycle::ReadyToUnload,
    ]
    .into_iter()
    .map(|lifecycle| {
        app.world_mut()
            .spawn((
                WorkstationWorkbench,
                lifecycle,
                UnattendedRecipeProcess::from_duration(DRY_FISH, required, expected_outputs),
                crate::gameplay::construction::workstation::WorkstationWorkbenchOwner(
                    Entity::from_bits(u64::from(lifecycle as u8) + 72),
                ),
            ))
            .id()
    })
    .collect::<Vec<_>>();

    run_unattended_timer_fixed_steps(&mut app, 1);

    assert_eq!(
        app.world()
            .entity(passive)
            .get::<UnattendedRecipeProcess>()
            .unwrap()
            .timer
            .accumulated(),
        GameTimeDuration::from_fixed_steps(1, &config)
    );
    for workbench in frozen_workbenches {
        assert_eq!(
            app.world()
                .entity(workbench)
                .get::<UnattendedRecipeProcess>()
                .unwrap()
                .timer
                .accumulated(),
            GameTimeDuration::default()
        );
    }
}

#[test]
fn unattended_process_completion_adds_outputs_with_freshness_and_transitions_to_ready_to_unload() {
    let mut app = unattended_timer_test_app();
    let config = *app.world().resource::<GameTimeConfig>();
    let resource_catalog = test_resource_catalog();
    let tuning = test_economy_tuning();
    let workstation = Entity::from_bits(77);
    let workbench = app
        .world_mut()
        .spawn((
            WorkstationWorkbench,
            WorkstationWorkbenchLifecycle::PassiveProcessing,
            Inventory::default(),
            UnattendedRecipeProcess::from_duration(
                DRY_FISH,
                GameTimeDuration::from_fixed_steps(1, &config),
                [ResourceAmount::new(test_id("dried_fish"), 1)],
            ),
            crate::gameplay::construction::workstation::WorkstationWorkbenchOwner(workstation),
        ))
        .id();

    run_unattended_timer_fixed_steps(&mut app, 1);

    let completion_time = *app.world().resource::<GameTime>();
    let mut expected = Inventory::default();
    expected.add(
        test_id("dried_fish"),
        1,
        completion_time,
        &config,
        &resource_catalog,
        &tuning,
    );

    let inventory = app.world().entity(workbench).get::<Inventory>().unwrap();
    assert_eq!(inventory.amount(test_id("dried_fish")), 1);
    assert_eq!(
        inventory.soonest_spoilage(test_id("dried_fish")),
        expected.soonest_spoilage(test_id("dried_fish"))
    );
    assert_eq!(
        app.world()
            .entity(workbench)
            .get::<WorkstationWorkbenchLifecycle>(),
        Some(&WorkstationWorkbenchLifecycle::ReadyToUnload)
    );
    assert!(
        app.world()
            .entity(workbench)
            .get::<UnattendedRecipeProcess>()
            .is_none()
    );
}

#[test]
fn unattended_process_completion_supports_multiple_output_resources_without_duplication() {
    let mut app = unattended_timer_test_app();
    let config = *app.world().resource::<GameTimeConfig>();
    let workstation = Entity::from_bits(78);
    let workbench = app
        .world_mut()
        .spawn((
            WorkstationWorkbench,
            WorkstationWorkbenchLifecycle::PassiveProcessing,
            Inventory::default(),
            UnattendedRecipeProcess::from_duration(
                DRY_FISH,
                GameTimeDuration::from_fixed_steps(1, &config),
                [
                    ResourceAmount::new(test_id("dried_fish"), 1),
                    ResourceAmount::new(test_id("dried_meat"), 2),
                ],
            ),
            crate::gameplay::construction::workstation::WorkstationWorkbenchOwner(workstation),
        ))
        .id();

    run_unattended_timer_fixed_steps(&mut app, 1);
    run_unattended_timer_fixed_steps(&mut app, 2);

    let inventory = app.world().entity(workbench).get::<Inventory>().unwrap();
    assert_eq!(inventory.amount(test_id("dried_fish")), 1);
    assert_eq!(inventory.amount(test_id("dried_meat")), 2);
    assert!(
        app.world()
            .entity(workbench)
            .get::<UnattendedRecipeProcess>()
            .is_none()
    );
}
