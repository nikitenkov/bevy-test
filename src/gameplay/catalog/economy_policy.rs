use bevy::asset::{AssetPlugin, io::file::FileAssetReader};
use serde::Deserialize;
use strum::IntoEnumIterator;

pub use crate::gameplay::economy::{
    ResourceTaxonomyPolicyAsset, ResourceTaxonomyRequirementAsset,
    ResourceTaxonomySemanticGroupAsset,
};
use crate::gameplay::presentation::placeholder::configs::{
    PlaceholderConfigLoadError, ResourceNodePlaceholderCatalogConfig,
    load_resource_node_placeholder_catalog_from_assets,
};
use crate::prelude::*;

const ECONOMY_POLICY_ASSET_PATH: &str = "data/economy/policy.ron";
const ECONOMY_POLICY_ID: &str = "economy policy";
const RESOURCE_NODE_PLACEHOLDER_CATALOG_ID: &str = "resource-node placeholder catalog";

pub mod selector_keys {
    pub const FRESH_HARVEST_FOOD: &str = "fresh_harvest_food";
    pub const RENEWABLE_RAW_FOOD: &str = "renewable_raw_food";
    pub const FINITE_RAW_FOOD: &str = "finite_raw_food";
    pub const RENEWABLE_CROP_FOOD: &str = "renewable_crop_food";
    pub const FISHING_TOOL: &str = "fishing_tool";
    pub const HUNTING_TOOL: &str = "hunting_tool";
    pub const CULTIVATION_TOOL: &str = "cultivation_tool";
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct EconomyPolicyAsset {
    #[serde(default)]
    pub required_resource_selectors: Vec<String>,
    #[serde(default)]
    pub resource_selectors: Vec<EconomyResourceSelectorAsset>,
    #[serde(default)]
    pub production_support_activities: Vec<ProductionSupportActivityPolicyAsset>,
    #[serde(default)]
    pub node_presentation_families: Vec<ResourceNodePresentationPolicyAsset>,
    #[serde(default)]
    pub spoilage_loss_categories: Vec<SpoilageLossCategoryPolicyAsset>,
    #[serde(default)]
    pub food_consumption: FoodConsumptionPolicyAsset,
    #[serde(default)]
    pub resource_taxonomy: ResourceTaxonomyPolicyAsset,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct EconomyResourceSelectorAsset {
    pub id: String,
    pub query: EconomyResourceSelectorQueryAsset,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub enum EconomyResourceSelectorQueryAsset {
    Exact(String),
    SingleConcept(String),
    AllConceptProviders(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProductionSupportActivityPolicyAsset {
    pub id: String,
    pub demand_source: ProductionSupportDemandSourceAsset,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub enum ProductionSupportDemandSourceAsset {
    ResourceNodeRole(String),
    HuntableFauna,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ResourceNodePresentationPolicyAsset {
    pub id: String,
    pub title: ResourceNodePresentationTitle,
    pub placeholder_profile: String,
    #[serde(default)]
    pub forest_stage_profiles: Option<ForestStagePlaceholderProfilesAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ForestStagePlaceholderProfilesAsset {
    pub stump_placeholder_profile: String,
    pub sapling_placeholder_profile: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SpoilageLossCategoryPolicyAsset {
    pub category: String,
    pub query: SpoilageLossCategoryQueryAsset,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub enum SpoilageLossCategoryQueryAsset {
    Exact(String),
    Family(ResourceFamily),
    Semantic(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct FoodConsumptionPolicyAsset {
    #[serde(default = "default_food_consumption_tiers")]
    pub tier_priority: Vec<String>,
    #[serde(default)]
    pub comparable_spoilage: FoodComparableSpoilagePolicyAsset,
    #[serde(default)]
    pub local_output_meals: LocalOutputMealPolicyAsset,
}

impl Default for FoodConsumptionPolicyAsset {
    fn default() -> Self {
        Self {
            tier_priority: default_food_consumption_tiers(),
            comparable_spoilage: FoodComparableSpoilagePolicyAsset::default(),
            local_output_meals: LocalOutputMealPolicyAsset::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
pub enum FoodComparableSpoilagePolicyAsset {
    #[default]
    SoonestDeadlineFirst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LocalOutputMealPolicyAsset {
    Disabled,
    CriticalHungerOnly,
    #[default]
    NoFetchableReadyMeals,
}

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct EconomyPolicy {
    required_resource_selectors: Box<[String]>,
    resource_selectors: HashMap<String, CompiledResourceSelector>,
    production_support_descriptors:
        HashMap<ProductionSupportActivity, ProductionSupportActivityDescriptor>,
    node_presentation_descriptors:
        HashMap<ResourceNodePresentationFamily, ResourceNodePresentationDescriptor>,
    spoilage_loss_categories: HashMap<ResourceId, SettlementSpoilageLossCategoryId>,
    food_consumption: FoodConsumptionPolicy,
    resource_taxonomy: ResourceTaxonomyPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoodConsumptionPolicy {
    tier_priority: HashMap<FoodPreferenceTier, u8>,
    comparable_spoilage: FoodComparableSpoilagePolicy,
    local_output_meals: LocalOutputMealPolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodComparableSpoilagePolicy {
    SoonestDeadlineFirst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LocalOutputMealPolicy {
    Disabled,
    CriticalHungerOnly,
    #[default]
    NoFetchableReadyMeals,
}

fn default_food_consumption_tiers() -> Vec<String> {
    vec![
        FoodPreferenceTier::Fresh.authored_key().to_string(),
        FoodPreferenceTier::Preserved.authored_key().to_string(),
        FoodPreferenceTier::LastResort.authored_key().to_string(),
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CompiledResourceSelector {
    Single(ResourceId),
    Multiple(Box<[ResourceId]>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceProviderSet<'a> {
    Single(ResourceId),
    Multiple(&'a [ResourceId]),
}

pub enum ResourceProviderSetIter<'a> {
    Single(Option<ResourceId>),
    Multiple(std::iter::Copied<std::slice::Iter<'a, ResourceId>>),
}

impl<'a> ResourceProviderSet<'a> {
    pub fn iter(self) -> ResourceProviderSetIter<'a> {
        match self {
            Self::Single(resource) => ResourceProviderSetIter::Single(Some(resource)),
            Self::Multiple(resources) => {
                ResourceProviderSetIter::Multiple(resources.iter().copied())
            }
        }
    }

    pub fn len(self) -> usize {
        match self {
            Self::Single(_) => 1,
            Self::Multiple(resources) => resources.len(),
        }
    }

    pub fn is_empty(self) -> bool {
        self.len() == 0
    }
}

impl Iterator for ResourceProviderSetIter<'_> {
    type Item = ResourceId;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Single(resource) => resource.take(),
            Self::Multiple(resources) => resources.next(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Self::Single(resource) => {
                let len = usize::from(resource.is_some());
                (len, Some(len))
            }
            Self::Multiple(resources) => resources.size_hint(),
        }
    }
}

impl ExactSizeIterator for ResourceProviderSetIter<'_> {}

pub fn load_economy_policy_asset_from_assets() -> Result<EconomyPolicyAsset, CatalogLoadError> {
    load_ron_from_assets(ECONOMY_POLICY_ASSET_PATH)
}

impl EconomyPolicy {
    pub fn load_from_assets(
        resource_catalog: &ResourceCatalog,
        node_catalog: &NodeCatalog,
    ) -> Result<Self, CatalogLoadError> {
        let asset = load_economy_policy_asset_from_assets()?;
        Self::from_asset(asset, resource_catalog, node_catalog)
    }

    pub fn from_asset(
        asset: EconomyPolicyAsset,
        resource_catalog: &ResourceCatalog,
        node_catalog: &NodeCatalog,
    ) -> Result<Self, CatalogLoadError> {
        let resource_taxonomy = compile_policy(&asset.resource_taxonomy)?;
        validate_catalog(resource_catalog, &resource_taxonomy)?;
        Self::from_asset_with_taxonomy(asset, resource_catalog, node_catalog, resource_taxonomy)
    }

    pub(crate) fn from_asset_with_taxonomy(
        asset: EconomyPolicyAsset,
        resource_catalog: &ResourceCatalog,
        node_catalog: &NodeCatalog,
        resource_taxonomy: ResourceTaxonomyPolicy,
    ) -> Result<Self, CatalogLoadError> {
        let EconomyPolicyAsset {
            required_resource_selectors,
            resource_selectors: selector_assets,
            production_support_activities,
            node_presentation_families,
            spoilage_loss_categories,
            food_consumption,
            resource_taxonomy: _,
        } = asset;

        let mut required_selector_keys = HashSet::new();
        for key in &required_resource_selectors {
            if !required_selector_keys.insert(key.as_str()) {
                return Err(CatalogLoadError::InvalidDefinition {
                    id: ECONOMY_POLICY_ID.into(),
                    reason: format!("required resource selector `{key}` is listed more than once")
                        .into_boxed_str(),
                });
            }
        }

        let mut resource_selectors = HashMap::with_capacity(selector_assets.len());
        for selector in selector_assets {
            let resource = resolve_resource_selector(resource_catalog, &selector)?;
            if resource_selectors
                .insert(selector.id.clone(), resource)
                .is_some()
            {
                return Err(CatalogLoadError::DuplicateId {
                    id: selector.id.into_boxed_str(),
                });
            }
        }

        for key in &required_resource_selectors {
            if !resource_selectors.contains_key(key) {
                return Err(CatalogLoadError::InvalidDefinition {
                    id: ECONOMY_POLICY_ID.into(),
                    reason: format!("missing required resource selector `{key}`").into_boxed_str(),
                });
            }
        }
        let production_support_descriptors = compile_production_support_descriptors(
            production_support_activities,
            resource_catalog,
            node_catalog,
        )?;
        let resource_node_placeholders = load_resource_node_placeholder_catalog_from_assets()
            .map_err(catalog_load_error_for_resource_node_placeholder_catalog)?;
        let node_presentation_descriptors = compile_node_presentation_descriptors(
            node_presentation_families,
            resource_catalog,
            node_catalog,
            &resource_node_placeholders,
        )?;
        let spoilage_loss_categories =
            compile_spoilage_loss_categories(spoilage_loss_categories, resource_catalog)?;
        let food_consumption = compile_food_consumption_policy(food_consumption)?;

        Ok(Self {
            required_resource_selectors: required_resource_selectors.into_boxed_slice(),
            resource_selectors,
            production_support_descriptors,
            node_presentation_descriptors,
            spoilage_loss_categories,
            food_consumption,
            resource_taxonomy,
        })
    }

    pub fn resource(&self, key: &str) -> Option<ResourceId> {
        match self.resource_selectors.get(key) {
            Some(CompiledResourceSelector::Single(resource)) => Some(*resource),
            _ => None,
        }
    }

    pub fn required_resource(&self, key: &str) -> Result<ResourceId, CatalogLoadError> {
        match self.resource_selectors.get(key) {
            Some(CompiledResourceSelector::Single(resource)) => Ok(*resource),
            Some(CompiledResourceSelector::Multiple(_)) => Err(CatalogLoadError::InvalidDefinition {
                id: ECONOMY_POLICY_ID.into(),
                reason: format!(
                    "resource selector `{key}` resolves multiple providers; use required_resources instead"
                )
                .into_boxed_str(),
            }),
            None => Err(CatalogLoadError::InvalidDefinition {
                id: ECONOMY_POLICY_ID.into(),
                reason: format!("missing required resource selector `{key}`").into_boxed_str(),
            }),
        }
    }

    pub fn expect_resource(&self, key: &str) -> ResourceId {
        self.required_resource(key).unwrap_or_else(|_| {
            panic!(
                "missing economy policy selector `{key}`; install_gameplay_catalogs should validate authored policy before runtime"
            )
        })
    }

    pub fn resources(&self, key: &str) -> Option<&[ResourceId]> {
        match self.resource_selectors.get(key) {
            Some(CompiledResourceSelector::Multiple(resources)) => Some(resources.as_ref()),
            _ => None,
        }
    }

    pub fn required_resources(&self, key: &str) -> Result<&[ResourceId], CatalogLoadError> {
        match self.resource_selectors.get(key) {
            Some(CompiledResourceSelector::Multiple(resources)) => Ok(resources.as_ref()),
            Some(CompiledResourceSelector::Single(_)) => Err(CatalogLoadError::InvalidDefinition {
                id: ECONOMY_POLICY_ID.into(),
                reason: format!(
                    "resource selector `{key}` resolves a single provider; use required_resource instead"
                )
                .into_boxed_str(),
            }),
            None => Err(CatalogLoadError::InvalidDefinition {
                id: ECONOMY_POLICY_ID.into(),
                reason: format!("missing required resource selector `{key}`").into_boxed_str(),
            }),
        }
    }

    pub fn expect_resources(&self, key: &str) -> &[ResourceId] {
        self.required_resources(key).unwrap_or_else(|_| {
            panic!(
                "missing or mismatched economy policy selector `{key}`; install_gameplay_catalogs should validate authored policy before runtime"
            )
        })
    }

    pub fn resource_providers(&self, key: &str) -> Option<ResourceProviderSet<'_>> {
        match self.resource_selectors.get(key) {
            Some(CompiledResourceSelector::Single(resource)) => {
                Some(ResourceProviderSet::Single(*resource))
            }
            Some(CompiledResourceSelector::Multiple(resources)) => {
                Some(ResourceProviderSet::Multiple(resources.as_ref()))
            }
            None => None,
        }
    }

    pub fn required_resource_providers(
        &self,
        key: &str,
    ) -> Result<ResourceProviderSet<'_>, CatalogLoadError> {
        self.resource_providers(key)
            .ok_or_else(|| CatalogLoadError::InvalidDefinition {
                id: ECONOMY_POLICY_ID.into(),
                reason: format!("missing required resource selector `{key}`").into_boxed_str(),
            })
    }

    pub fn expect_resource_providers(&self, key: &str) -> ResourceProviderSet<'_> {
        self.required_resource_providers(key).unwrap_or_else(|_| {
            panic!(
                "missing economy policy selector `{key}`; install_gameplay_catalogs should validate authored policy before runtime"
            )
        })
    }

    pub fn required_resource_selectors(&self) -> impl Iterator<Item = &str> + '_ {
        self.required_resource_selectors.iter().map(String::as_str)
    }

    pub fn food_consumption(&self) -> &FoodConsumptionPolicy {
        &self.food_consumption
    }

    pub fn local_output_meal_policy(&self) -> LocalOutputMealPolicy {
        self.food_consumption.local_output_meals()
    }

    pub fn production_support_descriptor(
        &self,
        activity: ProductionSupportActivity,
    ) -> Option<ProductionSupportActivityDescriptor> {
        self.production_support_descriptors.get(&activity).copied()
    }

    pub fn production_support_demand_source(
        &self,
        activity: ProductionSupportActivity,
    ) -> Option<ProductionSupportDemandSource> {
        self.production_support_descriptor(activity)
            .map(|descriptor| descriptor.demand_source)
    }

    pub fn production_support_activity_registry(&self) -> ProductionSupportActivityRegistry {
        ProductionSupportActivityRegistry {
            descriptors: self.production_support_descriptors.clone(),
        }
    }

    pub fn resource_node_presentation_descriptor(
        &self,
        family: ResourceNodePresentationFamily,
    ) -> Option<&ResourceNodePresentationDescriptor> {
        self.node_presentation_descriptors.get(&family)
    }

    pub fn resource_node_presentation_registry(&self) -> ResourceNodePresentationRegistry {
        ResourceNodePresentationRegistry {
            descriptors: self.node_presentation_descriptors.clone(),
        }
    }

    pub fn resource_taxonomy(&self) -> &ResourceTaxonomyPolicy {
        &self.resource_taxonomy
    }

    pub fn spoilage_loss_category(
        &self,
        resource: ResourceId,
    ) -> Option<SettlementSpoilageLossCategoryId> {
        self.spoilage_loss_categories.get(&resource).copied()
    }
}

impl FoodConsumptionPolicy {
    pub fn tier_rank(&self, tier: FoodPreferenceTier) -> u8 {
        self.tier_priority
            .get(&tier)
            .copied()
            .unwrap_or(u8::MAX.saturating_sub(1))
    }

    pub const fn comparable_spoilage(&self) -> FoodComparableSpoilagePolicy {
        self.comparable_spoilage
    }

    pub const fn local_output_meals(&self) -> LocalOutputMealPolicy {
        self.local_output_meals
    }
}

fn load_ron_from_assets<T: for<'de> Deserialize<'de>>(path: &str) -> Result<T, CatalogLoadError> {
    let resolved_path = asset_path(path);
    let content =
        std::fs::read_to_string(&resolved_path).map_err(|error| CatalogLoadError::ReadFailed {
            path: resolved_path.display().to_string().into_boxed_str(),
            message: error.to_string().into_boxed_str(),
        })?;

    ron::from_str(&content).map_err(|error| CatalogLoadError::ParseFailed {
        path: resolved_path.display().to_string().into_boxed_str(),
        message: error.to_string().into_boxed_str(),
    })
}

fn asset_path(path: &str) -> std::path::PathBuf {
    FileAssetReader::get_base_path()
        .join(Path::new(&AssetPlugin::default().file_path))
        .join(path)
}

fn resolve_resource_selector(
    resource_catalog: &ResourceCatalog,
    selector: &EconomyResourceSelectorAsset,
) -> Result<CompiledResourceSelector, CatalogLoadError> {
    match &selector.query {
        EconomyResourceSelectorQueryAsset::Exact(resource_key) => resource_catalog
            .resolve(resource_key)
            .map(CompiledResourceSelector::Single)
            .map_err(|reason| CatalogLoadError::InvalidDefinition {
                id: selector.id.clone().into_boxed_str(),
                reason: reason.into_boxed_str(),
            }),
        EconomyResourceSelectorQueryAsset::SingleConcept(concept_key) => resource_catalog
            .resolve_concept(concept_key)
            .map_err(|reason| CatalogLoadError::InvalidDefinition {
                id: selector.id.clone().into_boxed_str(),
                reason: reason.into_boxed_str(),
            })
            .and_then(|concept| {
                resource_catalog
                    .unique_resource_for_concept(concept)
                    .map_err(|reason| CatalogLoadError::InvalidDefinition {
                        id: selector.id.clone().into_boxed_str(),
                        reason: reason.into_boxed_str(),
                    })
            })?
            .map(CompiledResourceSelector::Single)
            .ok_or_else(|| CatalogLoadError::InvalidDefinition {
                id: selector.id.clone().into_boxed_str(),
                reason: format!("missing resource for concept `{concept_key}`").into_boxed_str(),
            }),
        EconomyResourceSelectorQueryAsset::AllConceptProviders(concept_key) => {
            let concept = resource_catalog
                .resolve_concept(concept_key)
                .map_err(|reason| CatalogLoadError::InvalidDefinition {
                    id: selector.id.clone().into_boxed_str(),
                    reason: reason.into_boxed_str(),
                })?;
            let resources = resource_catalog
                .resources_for_concept(concept)
                .collect::<Vec<_>>();
            if resources.is_empty() {
                return Err(CatalogLoadError::InvalidDefinition {
                    id: selector.id.clone().into_boxed_str(),
                    reason: format!("missing resource for concept `{concept_key}`")
                        .into_boxed_str(),
                });
            }

            Ok(CompiledResourceSelector::Multiple(
                resources.into_boxed_slice(),
            ))
        }
    }
}

fn compile_production_support_descriptors(
    assets: Vec<ProductionSupportActivityPolicyAsset>,
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
) -> Result<HashMap<ProductionSupportActivity, ProductionSupportActivityDescriptor>, CatalogLoadError>
{
    let mut descriptors = HashMap::with_capacity(assets.len());

    for asset in assets {
        let activity = resource_catalog
            .resolve_support_activity(&asset.id)
            .map_err(|reason| CatalogLoadError::InvalidDefinition {
                id: asset.id.clone().into_boxed_str(),
                reason: reason.into_boxed_str(),
            })?;
        let descriptor = ProductionSupportActivityDescriptor {
            demand_source: match &asset.demand_source {
                ProductionSupportDemandSourceAsset::ResourceNodeRole(role_key) => {
                    ProductionSupportDemandSource::ResourceNodeRole(
                        node_catalog.resolve_role(role_key).map_err(|reason| {
                            CatalogLoadError::InvalidDefinition {
                                id: asset.id.clone().into_boxed_str(),
                                reason: reason.into_boxed_str(),
                            }
                        })?,
                    )
                }
                ProductionSupportDemandSourceAsset::HuntableFauna => {
                    ProductionSupportDemandSource::HuntableFauna
                }
            },
        };

        if descriptors.insert(activity, descriptor).is_some() {
            return Err(CatalogLoadError::DuplicateId {
                id: asset.id.into_boxed_str(),
            });
        }
    }

    for (resource, definition) in resource_catalog.entries() {
        let Some(posture) = definition
            .ui
            .production_support
            .as_ref()
            .and_then(|support| support.posture.as_ref())
        else {
            continue;
        };
        if descriptors.contains_key(&posture.activity) {
            continue;
        }

        return Err(CatalogLoadError::InvalidDefinition {
            id: ECONOMY_POLICY_ID.into(),
            reason: format!(
                "missing production support descriptor for activity `{}` used by resource `{}`",
                resource_catalog.display_support_activity(posture.activity),
                resource_catalog.key(resource),
            )
            .into_boxed_str(),
        });
    }

    Ok(descriptors)
}

fn compile_node_presentation_descriptors(
    assets: Vec<ResourceNodePresentationPolicyAsset>,
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
    placeholder_catalog: &ResourceNodePlaceholderCatalogConfig,
) -> Result<
    HashMap<ResourceNodePresentationFamily, ResourceNodePresentationDescriptor>,
    CatalogLoadError,
> {
    let mut descriptors = HashMap::with_capacity(assets.len());

    for asset in assets {
        let family = node_catalog
            .resolve_presentation_family(&asset.id)
            .map_err(|reason| CatalogLoadError::InvalidDefinition {
                id: asset.id.clone().into_boxed_str(),
                reason: reason.into_boxed_str(),
            })?;
        let ResourceNodePresentationPolicyAsset {
            id,
            title,
            placeholder_profile,
            forest_stage_profiles,
        } = asset;

        validate_resource_node_placeholder_profile(
            &id,
            &placeholder_profile,
            resource_catalog,
            placeholder_catalog,
        )?;
        let forest_stage_profiles = compile_forest_stage_placeholder_profiles(
            &id,
            forest_stage_profiles,
            resource_catalog,
            placeholder_catalog,
        )?;

        let descriptor = ResourceNodePresentationDescriptor {
            title,
            placeholder_profile: placeholder_profile.into_boxed_str(),
            forest_stage_profiles,
        };
        if descriptors.insert(family, descriptor).is_some() {
            return Err(CatalogLoadError::DuplicateId {
                id: id.into_boxed_str(),
            });
        }
    }

    let required_families = node_catalog
        .entries()
        .map(|(_, definition)| definition.presentation_family())
        .collect::<HashSet<_>>();
    for family in required_families {
        if descriptors.contains_key(&family) {
            continue;
        }

        return Err(CatalogLoadError::InvalidDefinition {
            id: ECONOMY_POLICY_ID.into(),
            reason: format!(
                "missing resource node presentation descriptor for family `{}`",
                node_catalog.display_presentation_family(family),
            )
            .into_boxed_str(),
        });
    }

    Ok(descriptors)
}

fn compile_forest_stage_placeholder_profiles(
    id: &str,
    asset: Option<ForestStagePlaceholderProfilesAsset>,
    resource_catalog: &ResourceCatalog,
    placeholder_catalog: &ResourceNodePlaceholderCatalogConfig,
) -> Result<Option<ForestStagePlaceholderProfiles>, CatalogLoadError> {
    let Some(asset) = asset else {
        return Ok(None);
    };
    validate_resource_node_placeholder_profile(
        id,
        &asset.stump_placeholder_profile,
        resource_catalog,
        placeholder_catalog,
    )?;
    validate_resource_node_placeholder_profile(
        id,
        &asset.sapling_placeholder_profile,
        resource_catalog,
        placeholder_catalog,
    )?;
    Ok(Some(ForestStagePlaceholderProfiles {
        stump_placeholder_profile: asset.stump_placeholder_profile.into_boxed_str(),
        sapling_placeholder_profile: asset.sapling_placeholder_profile.into_boxed_str(),
    }))
}

fn validate_resource_node_placeholder_profile(
    id: &str,
    placeholder_profile: &str,
    resource_catalog: &ResourceCatalog,
    placeholder_catalog: &ResourceNodePlaceholderCatalogConfig,
) -> Result<(), CatalogLoadError> {
    if !placeholder_catalog.has_profile(placeholder_profile) {
        return Err(CatalogLoadError::InvalidDefinition {
            id: id.into(),
            reason: format!("unknown resource node placeholder profile `{placeholder_profile}`")
                .into_boxed_str(),
        });
    }

    if placeholder_catalog.uses_loose_pile_visual_selector(placeholder_profile) {
        for (resource, definition) in resource_catalog.entries() {
            let Some(loose_pile_visual) = definition.presentation.loose_pile_visual else {
                continue;
            };
            if placeholder_catalog
                .resolve_profile(placeholder_profile, Some(loose_pile_visual))
                .is_some()
            {
                continue;
            }

            return Err(CatalogLoadError::InvalidDefinition {
                id: id.into(),
                reason: format!(
                    "resource node placeholder profile `{placeholder_profile}` is missing a loose-pile mapping for resource `{}`",
                    resource_catalog.key(resource),
                )
                .into_boxed_str(),
            });
        }
    }

    Ok(())
}

fn catalog_load_error_for_resource_node_placeholder_catalog(
    error: PlaceholderConfigLoadError,
) -> CatalogLoadError {
    match error {
        PlaceholderConfigLoadError::ReadFailed { path, message } => {
            CatalogLoadError::ReadFailed { path, message }
        }
        PlaceholderConfigLoadError::ParseFailed { path, message } => {
            CatalogLoadError::ParseFailed { path, message }
        }
        other => CatalogLoadError::InvalidDefinition {
            id: RESOURCE_NODE_PLACEHOLDER_CATALOG_ID.into(),
            reason: other.to_string().into_boxed_str(),
        },
    }
}

fn compile_spoilage_loss_categories(
    assets: Vec<SpoilageLossCategoryPolicyAsset>,
    resource_catalog: &ResourceCatalog,
) -> Result<HashMap<ResourceId, SettlementSpoilageLossCategoryId>, CatalogLoadError> {
    let mut categories = HashMap::new();

    for asset in assets {
        let category = SettlementSpoilageLossCategoryId::from_authored_key(&asset.category);
        let matches = match &asset.query {
            SpoilageLossCategoryQueryAsset::Exact(resource_key) => {
                vec![resource_catalog.resolve(resource_key).map_err(|reason| {
                    CatalogLoadError::InvalidDefinition {
                        id: asset.category.clone().into_boxed_str(),
                        reason: reason.into_boxed_str(),
                    }
                })?]
            }
            SpoilageLossCategoryQueryAsset::Family(family) => resource_catalog
                .iter()
                .filter(|resource| resource_catalog.family(*resource) == *family)
                .collect::<Vec<_>>(),
            SpoilageLossCategoryQueryAsset::Semantic(semantic_key) => {
                let semantic =
                    resource_catalog
                        .resolve_semantic(semantic_key)
                        .map_err(|reason| CatalogLoadError::InvalidDefinition {
                            id: asset.category.clone().into_boxed_str(),
                            reason: reason.into_boxed_str(),
                        })?;
                resource_catalog
                    .resources_with_semantic(semantic)
                    .collect::<Vec<_>>()
            }
        };

        for resource in matches {
            let Some(existing) = categories.insert(resource, category) else {
                continue;
            };
            if existing == category {
                continue;
            }

            return Err(CatalogLoadError::InvalidDefinition {
                id: asset.category.clone().into_boxed_str(),
                reason: format!(
                    "resource `{}` matches multiple spoilage loss categories",
                    resource_catalog.key(resource),
                )
                .into_boxed_str(),
            });
        }
    }

    Ok(categories)
}

fn compile_food_consumption_policy(
    asset: FoodConsumptionPolicyAsset,
) -> Result<FoodConsumptionPolicy, CatalogLoadError> {
    let mut tier_priority = HashMap::new();
    for (rank, tier_key) in asset.tier_priority.into_iter().enumerate() {
        let tier = FoodPreferenceTier::from_authored_key(&tier_key).map_err(|reason: String| {
            CatalogLoadError::InvalidDefinition {
                id: ECONOMY_POLICY_ID.into(),
                reason: reason.into_boxed_str(),
            }
        })?;
        if tier_priority.insert(tier, rank as u8).is_some() {
            return Err(CatalogLoadError::InvalidDefinition {
                id: ECONOMY_POLICY_ID.into(),
                reason: format!("food consumption tier `{tier_key}` is listed more than once")
                    .into_boxed_str(),
            });
        }
    }

    let missing_tiers = FoodPreferenceTier::iter()
        .filter(|tier| !tier_priority.contains_key(tier))
        .map(|tier: FoodPreferenceTier| tier.authored_key())
        .collect::<Vec<_>>();
    if !missing_tiers.is_empty() {
        return Err(CatalogLoadError::InvalidDefinition {
            id: ECONOMY_POLICY_ID.into(),
            reason: format!(
                "food consumption tier priority is missing: {}",
                missing_tiers.join(", ")
            )
            .into_boxed_str(),
        });
    }

    let comparable_spoilage = match asset.comparable_spoilage {
        FoodComparableSpoilagePolicyAsset::SoonestDeadlineFirst => {
            FoodComparableSpoilagePolicy::SoonestDeadlineFirst
        }
    };
    let local_output_meals = match asset.local_output_meals {
        LocalOutputMealPolicyAsset::Disabled => LocalOutputMealPolicy::Disabled,
        LocalOutputMealPolicyAsset::CriticalHungerOnly => LocalOutputMealPolicy::CriticalHungerOnly,
        LocalOutputMealPolicyAsset::NoFetchableReadyMeals => {
            LocalOutputMealPolicy::NoFetchableReadyMeals
        }
    };

    Ok(FoodConsumptionPolicy {
        tier_priority,
        comparable_spoilage,
        local_output_meals,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::economy::test_support::{
        ResourceCatalogAsset, ResourceDefinitionAssetTestExt, TestNodeCatalogAssetBuilder,
        fixed_resource_node_asset, resource_asset, test_node_catalog, test_node_role,
        test_support_activity,
    };
    use crate::prelude::*;

    fn authored_node_presentation_families() -> Vec<ResourceNodePresentationPolicyAsset> {
        load_ron_from_assets::<EconomyPolicyAsset>(ECONOMY_POLICY_ASSET_PATH)
            .expect("tests should load the authored economy policy")
            .node_presentation_families
    }

    fn authored_resource_taxonomy() -> ResourceTaxonomyPolicyAsset {
        load_ron_from_assets::<EconomyPolicyAsset>(ECONOMY_POLICY_ASSET_PATH)
            .expect("tests should load the authored economy policy")
            .resource_taxonomy
    }

    fn base_policy_asset() -> EconomyPolicyAsset {
        EconomyPolicyAsset {
            required_resource_selectors: vec![],
            resource_selectors: vec![],
            production_support_activities: vec![],
            node_presentation_families: authored_node_presentation_families(),
            spoilage_loss_categories: vec![],
            food_consumption: FoodConsumptionPolicyAsset::default(),
            resource_taxonomy: authored_resource_taxonomy(),
        }
    }

    fn custom_taxonomy_asset() -> ResourceTaxonomyPolicyAsset {
        ResourceTaxonomyPolicyAsset {
            semantic_groups: vec![
                ResourceTaxonomySemanticGroupAsset {
                    id: String::from("direct_consumability"),
                    semantics: vec![String::from("ready_to_eat")],
                },
                ResourceTaxonomySemanticGroupAsset {
                    id: String::from("consumption_preference"),
                    semantics: vec![String::from("ready_to_eat")],
                },
                ResourceTaxonomySemanticGroupAsset {
                    id: String::from("food_source_role"),
                    semantics: vec![String::from("foraged"), String::from("hunted")],
                },
                ResourceTaxonomySemanticGroupAsset {
                    id: String::from("recipe_input_role"),
                    semantics: vec![String::from("processable")],
                },
                ResourceTaxonomySemanticGroupAsset {
                    id: String::from("storage_stability"),
                    semantics: vec![String::from("shelf_stable")],
                },
                ResourceTaxonomySemanticGroupAsset {
                    id: String::from("convertible_food_potential"),
                    semantics: vec![String::from("processable")],
                },
                ResourceTaxonomySemanticGroupAsset {
                    id: String::from("world_harvest_role"),
                    semantics: vec![String::from("foraged"), String::from("hunted")],
                },
                ResourceTaxonomySemanticGroupAsset {
                    id: String::from("material_source"),
                    semantics: vec![String::from("harvest_material")],
                },
            ],
            exclusive_semantic_groups: vec![
                String::from("consumption_preference"),
                String::from("world_harvest_role"),
            ],
            required_group_combinations: vec![ResourceTaxonomyRequirementAsset {
                when_group: String::from("food_source_role"),
                require_any_of_groups: vec![
                    String::from("direct_consumability"),
                    String::from("convertible_food_potential"),
                ],
            }],
        }
    }

    fn empty_node_catalog(resource_catalog: &ResourceCatalog) -> NodeCatalog {
        NodeCatalog::from_asset(TestNodeCatalogAssetBuilder::new().build(), resource_catalog)
            .expect("taxonomy tests should build an empty node catalog")
    }

    #[test]
    fn policy_resolves_exact_single_concept_and_multi_provider_resource_selectors() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![
                resource_asset(
                    "berries",
                    "Berries",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_concepts(&["fresh_harvest_food"]),
                resource_asset(
                    "apples",
                    "Apples",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_concepts(&["fresh_harvest_food"]),
                resource_asset(
                    "raw_fish",
                    "Raw Fish",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_concepts(&["renewable_raw_food"]),
            ],
        })
        .unwrap();
        let node_catalog = test_node_catalog();
        let berries = resource_catalog.resolve("berries").unwrap();
        let apples = resource_catalog.resolve("apples").unwrap();
        let raw_fish = resource_catalog.resolve("raw_fish").unwrap();

        let mut asset = base_policy_asset();
        asset.required_resource_selectors = vec![
            String::from("renewable_raw_food"),
            String::from("all_fresh_harvest_food"),
        ];
        asset.resource_selectors = vec![
            EconomyResourceSelectorAsset {
                id: String::from("renewable_raw_food"),
                query: EconomyResourceSelectorQueryAsset::SingleConcept(String::from(
                    "renewable_raw_food",
                )),
            },
            EconomyResourceSelectorAsset {
                id: String::from("all_fresh_harvest_food"),
                query: EconomyResourceSelectorQueryAsset::AllConceptProviders(String::from(
                    "fresh_harvest_food",
                )),
            },
            EconomyResourceSelectorAsset {
                id: String::from("exact_raw_food_buffer"),
                query: EconomyResourceSelectorQueryAsset::Exact(String::from("raw_fish")),
            },
        ];

        let policy = EconomyPolicy::from_asset(asset, &resource_catalog, &node_catalog).unwrap();

        assert_eq!(
            policy.required_resource_selectors().collect::<Vec<_>>(),
            vec!["renewable_raw_food", "all_fresh_harvest_food"]
        );
        assert_eq!(policy.resource("renewable_raw_food"), Some(raw_fish));
        assert_eq!(
            policy
                .resources("all_fresh_harvest_food")
                .map(<[_]>::to_vec),
            Some(vec![berries, apples])
        );
        assert_eq!(
            policy
                .required_resources("all_fresh_harvest_food")
                .map(<[_]>::to_vec),
            Ok(vec![berries, apples])
        );
        assert_eq!(policy.resource("all_fresh_harvest_food"), None);
        assert_eq!(
            policy.required_resource("all_fresh_harvest_food"),
            Err(CatalogLoadError::InvalidDefinition {
                id: "economy policy".into(),
                reason: "resource selector `all_fresh_harvest_food` resolves multiple providers; use required_resources instead".into(),
            })
        );
        assert_eq!(
            policy.required_resources("renewable_raw_food"),
            Err(CatalogLoadError::InvalidDefinition {
                id: "economy policy".into(),
                reason: "resource selector `renewable_raw_food` resolves a single provider; use required_resource instead".into(),
            })
        );
        assert_eq!(policy.resource("exact_raw_food_buffer"), Some(raw_fish));
    }

    #[test]
    fn policy_resource_provider_sets_cover_single_and_plural_selectors() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![
                resource_asset(
                    "berries",
                    "Berries",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_concepts(&["fresh_harvest_food"]),
                resource_asset(
                    "apples",
                    "Apples",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_concepts(&["fresh_harvest_food"]),
                resource_asset(
                    "raw_fish",
                    "Raw Fish",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_concepts(&["renewable_raw_food"]),
            ],
        })
        .unwrap();
        let node_catalog = test_node_catalog();
        let berries = resource_catalog.resolve("berries").unwrap();
        let apples = resource_catalog.resolve("apples").unwrap();
        let raw_fish = resource_catalog.resolve("raw_fish").unwrap();

        let mut asset = base_policy_asset();
        asset.required_resource_selectors = vec![
            String::from("exact_raw_food"),
            String::from("renewable_raw_food"),
            String::from("all_fresh_harvest_food"),
        ];
        asset.resource_selectors = vec![
            EconomyResourceSelectorAsset {
                id: String::from("exact_raw_food"),
                query: EconomyResourceSelectorQueryAsset::Exact(String::from("raw_fish")),
            },
            EconomyResourceSelectorAsset {
                id: String::from("renewable_raw_food"),
                query: EconomyResourceSelectorQueryAsset::SingleConcept(String::from(
                    "renewable_raw_food",
                )),
            },
            EconomyResourceSelectorAsset {
                id: String::from("all_fresh_harvest_food"),
                query: EconomyResourceSelectorQueryAsset::AllConceptProviders(String::from(
                    "fresh_harvest_food",
                )),
            },
        ];

        let policy = EconomyPolicy::from_asset(asset, &resource_catalog, &node_catalog).unwrap();

        let exact_providers = policy
            .required_resource_providers("exact_raw_food")
            .unwrap();
        assert_eq!(exact_providers.len(), 1);
        assert_eq!(exact_providers.iter().collect::<Vec<_>>(), vec![raw_fish]);

        let single_concept_providers = policy
            .resource_providers("renewable_raw_food")
            .expect("single concept selector should produce providers");
        assert_eq!(single_concept_providers.len(), 1);
        assert_eq!(
            single_concept_providers.iter().collect::<Vec<_>>(),
            vec![raw_fish]
        );

        let all_concept_providers = policy.expect_resource_providers("all_fresh_harvest_food");
        assert_eq!(all_concept_providers.len(), 2);
        assert_eq!(
            all_concept_providers.iter().collect::<Vec<_>>(),
            vec![berries, apples]
        );
        assert!(!all_concept_providers.is_empty());
    }

    #[test]
    fn policy_rejects_single_concept_selectors_when_concept_has_multiple_providers() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![
                resource_asset(
                    "berries",
                    "Berries",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_concepts(&["fresh_harvest_food"]),
                resource_asset(
                    "apples",
                    "Apples",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_concepts(&["fresh_harvest_food"]),
            ],
        })
        .unwrap();
        let node_catalog = test_node_catalog();

        assert_eq!(
            EconomyPolicy::from_asset(
                EconomyPolicyAsset {
                    resource_selectors: vec![EconomyResourceSelectorAsset {
                        id: String::from("fresh_harvest_food"),
                        query: EconomyResourceSelectorQueryAsset::SingleConcept(String::from(
                            "fresh_harvest_food",
                        )),
                    }],
                    ..base_policy_asset()
                },
                &resource_catalog,
                &node_catalog,
            ),
            Err(CatalogLoadError::InvalidDefinition {
                id: "fresh_harvest_food".into(),
                reason: "resource concept `fresh_harvest_food` has 2 providers; use resources_for_concept for multi-provider lookups".into(),
            })
        );
    }

    #[test]
    fn policy_rejects_missing_required_resource_selector_entries() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![resource_asset(
                "stone",
                "Stone",
                ResourceFamily::from_authored_key("material"),
            )],
        })
        .unwrap();
        let node_catalog = test_node_catalog();

        assert_eq!(
            EconomyPolicy::from_asset(
                EconomyPolicyAsset {
                    required_resource_selectors: vec![String::from("hunting_tool")],
                    ..base_policy_asset()
                },
                &resource_catalog,
                &node_catalog,
            ),
            Err(CatalogLoadError::InvalidDefinition {
                id: "economy policy".into(),
                reason: "missing required resource selector `hunting_tool`".into(),
            })
        );
    }

    #[test]
    fn policy_loads_authored_food_consumption_priority_from_assets() {
        let resource_catalog = test_resource_catalog();
        let node_catalog = test_node_catalog();

        let policy = EconomyPolicy::load_from_assets(&resource_catalog, &node_catalog).unwrap();

        assert_eq!(
            policy
                .food_consumption()
                .tier_rank(FoodPreferenceTier::Fresh),
            0
        );
        assert_eq!(
            policy
                .food_consumption()
                .tier_rank(FoodPreferenceTier::Preserved),
            1
        );
        assert_eq!(
            policy
                .food_consumption()
                .tier_rank(FoodPreferenceTier::LastResort),
            2
        );
        assert_eq!(
            policy.food_consumption().comparable_spoilage(),
            FoodComparableSpoilagePolicy::SoonestDeadlineFirst
        );
        assert_eq!(
            policy.food_consumption().local_output_meals(),
            LocalOutputMealPolicy::NoFetchableReadyMeals
        );
    }

    #[test]
    fn policy_loads_authored_fresh_food_provider_pool_from_assets() {
        let resource_catalog = test_resource_catalog();
        let node_catalog = test_node_catalog();
        let berries = resource_catalog.resolve("berries").unwrap();
        let apples = resource_catalog.resolve("apples").unwrap();
        let barley = resource_catalog.resolve("barley_sheaf").unwrap();

        let policy = EconomyPolicy::load_from_assets(&resource_catalog, &node_catalog).unwrap();
        let fresh_providers = policy.expect_resource_providers(selector_keys::FRESH_HARVEST_FOOD);

        assert_eq!(fresh_providers.len(), 2);
        assert_eq!(
            fresh_providers.iter().collect::<Vec<_>>(),
            vec![berries, apples]
        );
        assert!(!fresh_providers.iter().any(|provider| provider == barley));
        assert_eq!(policy.resource(selector_keys::FRESH_HARVEST_FOOD), None);
    }

    #[test]
    fn policy_rejects_duplicate_food_consumption_tiers() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![resource_asset(
                "stone",
                "Stone",
                ResourceFamily::from_authored_key("material"),
            )],
        })
        .unwrap();
        let node_catalog = empty_node_catalog(&resource_catalog);
        let mut asset = base_policy_asset();
        asset.node_presentation_families = vec![];
        asset.food_consumption = FoodConsumptionPolicyAsset {
            tier_priority: vec![
                String::from("fresh"),
                String::from("fresh"),
                String::from("last_resort"),
            ],
            comparable_spoilage: FoodComparableSpoilagePolicyAsset::default(),
            ..FoodConsumptionPolicyAsset::default()
        };

        assert_eq!(
            EconomyPolicy::from_asset(asset, &resource_catalog, &node_catalog),
            Err(CatalogLoadError::InvalidDefinition {
                id: "economy policy".into(),
                reason: "food consumption tier `fresh` is listed more than once".into(),
            })
        );
    }

    #[test]
    fn policy_rejects_missing_food_consumption_tiers() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![resource_asset(
                "stone",
                "Stone",
                ResourceFamily::from_authored_key("material"),
            )],
        })
        .unwrap();
        let node_catalog = empty_node_catalog(&resource_catalog);
        let mut asset = base_policy_asset();
        asset.node_presentation_families = vec![];
        asset.food_consumption = FoodConsumptionPolicyAsset {
            tier_priority: vec![String::from("fresh"), String::from("last_resort")],
            comparable_spoilage: FoodComparableSpoilagePolicyAsset::default(),
            ..FoodConsumptionPolicyAsset::default()
        };

        assert_eq!(
            EconomyPolicy::from_asset(asset, &resource_catalog, &node_catalog),
            Err(CatalogLoadError::InvalidDefinition {
                id: "economy policy".into(),
                reason: "food consumption tier priority is missing: preserved".into(),
            })
        );
    }

    #[test]
    fn food_consumption_policy_drives_hunger_selection_order() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![
                resource_asset(
                    "berries",
                    "Berries",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_semantics(&["fresh_edible", "renewable_food"])
                .with_spoilage_hours(72),
                resource_asset(
                    "dried_meat",
                    "Dried Meat",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_semantics(&["preserved_edible", "finite_food"]),
            ],
        })
        .unwrap();
        let node_catalog = empty_node_catalog(&resource_catalog);
        let berries = resource_catalog.resolve("berries").unwrap();
        let dried_meat = resource_catalog.resolve("dried_meat").unwrap();
        let mut inventory = crate::gameplay::economy::Inventory::default();
        inventory.add_stable(berries, 1);
        inventory.add_stable(dried_meat, 1);
        let mut asset = base_policy_asset();
        asset.node_presentation_families = vec![];
        asset.food_consumption = FoodConsumptionPolicyAsset {
            tier_priority: vec![
                String::from("preserved"),
                String::from("fresh"),
                String::from("last_resort"),
            ],
            comparable_spoilage: FoodComparableSpoilagePolicyAsset::default(),
            ..FoodConsumptionPolicyAsset::default()
        };

        let policy = EconomyPolicy::from_asset(asset, &resource_catalog, &node_catalog).unwrap();

        let selected = [berries, dried_meat].into_iter().min_by_key(|resource| {
            crate::gameplay::economy::hunger_food_preference_key(
                Some(policy.food_consumption()),
                &resource_catalog,
                &inventory,
                *resource,
            )
        });

        assert_eq!(selected, Some(dried_meat));
    }

    #[test]
    fn policy_compiles_production_support_demand_sources_from_authored_ids() {
        let resource_catalog = test_resource_catalog();
        let node_catalog = test_node_catalog();

        let mut asset = base_policy_asset();
        asset.production_support_activities = vec![
            ProductionSupportActivityPolicyAsset {
                id: String::from("fishing"),
                demand_source: ProductionSupportDemandSourceAsset::ResourceNodeRole(String::from(
                    "fishing_source",
                )),
            },
            ProductionSupportActivityPolicyAsset {
                id: String::from("hunting"),
                demand_source: ProductionSupportDemandSourceAsset::HuntableFauna,
            },
            ProductionSupportActivityPolicyAsset {
                id: String::from("berry_gathering"),
                demand_source: ProductionSupportDemandSourceAsset::ResourceNodeRole(String::from(
                    "berry_source",
                )),
            },
            ProductionSupportActivityPolicyAsset {
                id: String::from("woodcutting"),
                demand_source: ProductionSupportDemandSourceAsset::ResourceNodeRole(String::from(
                    "woodcutting_source",
                )),
            },
            ProductionSupportActivityPolicyAsset {
                id: String::from("grain_preparation"),
                demand_source: ProductionSupportDemandSourceAsset::ResourceNodeRole(String::from(
                    "grain_source",
                )),
            },
        ];

        let policy = EconomyPolicy::from_asset(asset, &resource_catalog, &node_catalog).unwrap();

        assert_eq!(
            policy.production_support_demand_source(test_support_activity("fishing")),
            Some(ProductionSupportDemandSource::ResourceNodeRole(
                test_node_role("fishing_source"),
            ))
        );
        assert_eq!(
            policy.production_support_demand_source(test_support_activity("hunting")),
            Some(ProductionSupportDemandSource::HuntableFauna)
        );
        assert_eq!(
            policy.production_support_demand_source(test_support_activity("woodcutting")),
            Some(ProductionSupportDemandSource::ResourceNodeRole(
                test_node_role("woodcutting_source"),
            ))
        );
        assert_eq!(
            policy.production_support_demand_source(test_support_activity("grain_preparation")),
            Some(ProductionSupportDemandSource::ResourceNodeRole(
                test_node_role("grain_source"),
            ))
        );
    }

    #[test]
    fn policy_loads_authored_food_spoilage_category_from_assets() {
        let resource_catalog = test_resource_catalog();
        let node_catalog = test_node_catalog();

        let policy = EconomyPolicy::load_from_assets(&resource_catalog, &node_catalog).unwrap();

        assert_eq!(
            policy.spoilage_loss_category(test_id("raw_meat")),
            Some(SettlementSpoilageLossCategoryId::from_authored_key("food"))
        );
    }

    #[test]
    fn policy_loads_authored_woodcutting_support_and_timber_tree_presentation() {
        let resource_catalog = test_resource_catalog();
        let node_catalog = test_node_catalog();

        let policy = EconomyPolicy::load_from_assets(&resource_catalog, &node_catalog).unwrap();
        let timber_tree_family = node_catalog
            .resolve_presentation_family("timber_tree")
            .unwrap();

        assert_eq!(
            policy.production_support_demand_source(test_support_activity("woodcutting")),
            Some(ProductionSupportDemandSource::ResourceNodeRole(
                test_node_role("woodcutting_source"),
            ))
        );
        assert_eq!(
            policy.resource_node_presentation_descriptor(timber_tree_family),
            Some(&ResourceNodePresentationDescriptor {
                title: ResourceNodePresentationTitle::ResourceNode,
                placeholder_profile: "timber_tree".into(),
                forest_stage_profiles: Some(ForestStagePlaceholderProfiles {
                    stump_placeholder_profile: "timber_tree_stump".into(),
                    sapling_placeholder_profile: "timber_tree_sapling".into(),
                }),
            })
        );
    }

    #[test]
    fn policy_compiles_custom_authored_spoilage_loss_categories() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![
                resource_asset(
                    "wild_herbs",
                    "Wild Herbs",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_semantics(&["ready_to_eat", "foraged"])
                .with_spoilage_hours(72),
                resource_asset(
                    "smoked_meat",
                    "Smoked Meat",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_semantics(&["shelf_stable"]),
            ],
        })
        .unwrap();
        let node_catalog = empty_node_catalog(&resource_catalog);
        let wild_herbs = resource_catalog.resolve("wild_herbs").unwrap();
        let smoked_meat = resource_catalog.resolve("smoked_meat").unwrap();

        let policy = EconomyPolicy::from_asset(
            EconomyPolicyAsset {
                required_resource_selectors: vec![],
                resource_selectors: vec![],
                production_support_activities: vec![],
                node_presentation_families: vec![],
                spoilage_loss_categories: vec![
                    SpoilageLossCategoryPolicyAsset {
                        category: String::from("herbs"),
                        query: SpoilageLossCategoryQueryAsset::Semantic(String::from("foraged")),
                    },
                    SpoilageLossCategoryPolicyAsset {
                        category: String::from("preserved_food"),
                        query: SpoilageLossCategoryQueryAsset::Exact(String::from("smoked_meat")),
                    },
                ],
                food_consumption: FoodConsumptionPolicyAsset::default(),
                resource_taxonomy: custom_taxonomy_asset(),
            },
            &resource_catalog,
            &node_catalog,
        )
        .unwrap();

        assert_eq!(
            policy.spoilage_loss_category(wild_herbs),
            Some(SettlementSpoilageLossCategoryId::from_authored_key("herbs"))
        );
        assert_eq!(
            policy.spoilage_loss_category(smoked_meat),
            Some(SettlementSpoilageLossCategoryId::from_authored_key(
                "preserved_food"
            ))
        );
    }

    #[test]
    fn policy_compiles_custom_authored_resource_taxonomy_rules() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![
                resource_asset(
                    "wild_herbs",
                    "Wild Herbs",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_semantics(&["ready_to_eat", "foraged"])
                .with_spoilage_hours(72),
                resource_asset(
                    "smoked_meat",
                    "Smoked Meat",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_semantics(&["shelf_stable"]),
            ],
        })
        .unwrap();
        let node_catalog = empty_node_catalog(&resource_catalog);

        let policy = EconomyPolicy::from_asset(
            EconomyPolicyAsset {
                required_resource_selectors: vec![],
                resource_selectors: vec![],
                production_support_activities: vec![],
                node_presentation_families: vec![],
                spoilage_loss_categories: vec![],
                food_consumption: FoodConsumptionPolicyAsset::default(),
                resource_taxonomy: custom_taxonomy_asset(),
            },
            &resource_catalog,
            &node_catalog,
        )
        .unwrap();

        let taxonomy = policy.resource_taxonomy();
        assert!(
            taxonomy
                .semantic_group(
                    crate::gameplay::economy::ResourceSemanticGroupId::from_authored_key(
                        "direct_consumability",
                    )
                )
                .is_some()
        );
        assert!(
            taxonomy
                .semantic_group(
                    crate::gameplay::economy::ResourceSemanticGroupId::from_authored_key(
                        "food_source_role",
                    )
                )
                .is_some()
        );
        let family_rule = resource_catalog
            .family_definition(ResourceFamily::from_authored_key("food"))
            .unwrap()
            .taxonomy_rule();
        assert_eq!(
            family_rule.allowed_groups().collect::<Vec<_>>(),
            vec![
                "direct_consumability",
                "consumption_preference",
                "food_source_role",
                "recipe_input_role",
                "storage_stability",
                "convertible_food_potential",
            ]
        );
        assert_eq!(family_rule.allows_perishable_resources(), true);
    }

    #[test]
    fn policy_rejects_resources_that_violate_authored_taxonomy_rules() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![
                resource_asset(
                    "wild_game",
                    "Wild Game",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_semantics(&["hunted"]),
            ],
        })
        .unwrap();
        let node_catalog = empty_node_catalog(&resource_catalog);

        assert_eq!(
            EconomyPolicy::from_asset(
                EconomyPolicyAsset {
                    required_resource_selectors: vec![],
                    resource_selectors: vec![],
                    production_support_activities: vec![],
                    node_presentation_families: vec![],
                    spoilage_loss_categories: vec![],
                    food_consumption: FoodConsumptionPolicyAsset::default(),
                    resource_taxonomy: custom_taxonomy_asset(),
                },
                &resource_catalog,
                &node_catalog,
            ),
            Err(CatalogLoadError::InvalidDefinition {
                id: "wild_game".into(),
                reason: "semantic group `food_source_role` requires one of [direct_consumability, convertible_food_potential]".into(),
            })
        );
    }

    #[test]
    fn policy_rejects_stable_food_store_without_direct_consumability() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![
                resource_asset(
                    "grain_cache",
                    "Grain Cache",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_semantics(&["raw_ingredient", "stable_food_store"]),
            ],
        })
        .unwrap();
        let node_catalog = empty_node_catalog(&resource_catalog);

        assert_eq!(
            EconomyPolicy::from_asset(base_policy_asset(), &resource_catalog, &node_catalog),
            Err(CatalogLoadError::InvalidDefinition {
                id: "grain_cache".into(),
                reason: "semantic group `storage_stability` requires one of [direct_consumability]"
                    .into(),
            })
        );
    }

    #[test]
    fn policy_rejects_resources_with_perishability_disallowed_by_authored_taxonomy() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![
                resource_asset(
                    "wet_clay",
                    "Wet Clay",
                    ResourceFamily::from_authored_key("material"),
                )
                .with_spoilage_hours(24),
            ],
        })
        .unwrap();
        let node_catalog = empty_node_catalog(&resource_catalog);

        assert_eq!(
            EconomyPolicy::from_asset(
                EconomyPolicyAsset {
                    required_resource_selectors: vec![],
                    resource_selectors: vec![],
                    production_support_activities: vec![],
                    node_presentation_families: vec![],
                    spoilage_loss_categories: vec![],
                    food_consumption: FoodConsumptionPolicyAsset::default(),
                    resource_taxonomy: authored_resource_taxonomy(),
                },
                &resource_catalog,
                &node_catalog,
            ),
            Err(CatalogLoadError::InvalidDefinition {
                id: "wet_clay".into(),
                reason: "Material resources cannot spoil".into(),
            })
        );
    }

    #[test]
    fn policy_rejects_resources_that_match_multiple_spoilage_loss_categories() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![
                resource_asset(
                    "wild_herbs",
                    "Wild Herbs",
                    ResourceFamily::from_authored_key("food"),
                )
                .with_semantics(&["ready_to_eat", "foraged"])
                .with_spoilage_hours(72),
            ],
        })
        .unwrap();
        let node_catalog = empty_node_catalog(&resource_catalog);

        assert_eq!(
            EconomyPolicy::from_asset(
                EconomyPolicyAsset {
                    required_resource_selectors: vec![],
                    resource_selectors: vec![],
                    production_support_activities: vec![],
                    node_presentation_families: vec![],
                    spoilage_loss_categories: vec![
                        SpoilageLossCategoryPolicyAsset {
                            category: String::from("food"),
                            query: SpoilageLossCategoryQueryAsset::Family(
                                ResourceFamily::from_authored_key("food")
                            ),
                        },
                        SpoilageLossCategoryPolicyAsset {
                            category: String::from("herbs"),
                            query: SpoilageLossCategoryQueryAsset::Semantic(String::from(
                                "foraged"
                            )),
                        },
                    ],
                    food_consumption: FoodConsumptionPolicyAsset::default(),
                    resource_taxonomy: custom_taxonomy_asset(),
                },
                &resource_catalog,
                &node_catalog,
            ),
            Err(CatalogLoadError::InvalidDefinition {
                id: "herbs".into(),
                reason: "resource `wild_herbs` matches multiple spoilage loss categories".into(),
            })
        );
    }

    #[test]
    fn policy_compiles_node_presentation_descriptors_from_authored_family_ids() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![resource_asset(
                "mushroom",
                "Mushroom",
                ResourceFamily::from_authored_key("food"),
            )],
        })
        .unwrap();
        let node_catalog = NodeCatalog::from_asset(
            TestNodeCatalogAssetBuilder::new()
                .with_node(fixed_resource_node_asset(
                    "mushroom_patch",
                    "Mushroom Patch",
                    "mushroom_patch",
                    &["mushroom_source"],
                    "mushroom",
                ))
                .build(),
            &resource_catalog,
        )
        .unwrap();

        let mut asset = base_policy_asset();
        asset.node_presentation_families = vec![ResourceNodePresentationPolicyAsset {
            id: String::from("mushroom_patch"),
            title: ResourceNodePresentationTitle::ResourceNode,
            placeholder_profile: String::from("berry_bush"),
            forest_stage_profiles: None,
        }];

        let policy = EconomyPolicy::from_asset(asset, &resource_catalog, &node_catalog).unwrap();

        let family = node_catalog
            .resolve_presentation_family("mushroom_patch")
            .unwrap();

        assert_eq!(
            policy.resource_node_presentation_descriptor(family),
            Some(&ResourceNodePresentationDescriptor {
                title: ResourceNodePresentationTitle::ResourceNode,
                placeholder_profile: "berry_bush".into(),
                forest_stage_profiles: None,
            })
        );

        let registry = policy.resource_node_presentation_registry();
        assert_eq!(
            registry.title(family),
            Some(ResourceNodePresentationTitle::ResourceNode)
        );
        assert_eq!(registry.placeholder_profile(family), Some("berry_bush"));
    }

    #[test]
    fn policy_rejects_missing_node_presentation_descriptors() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![resource_asset(
                "mushroom",
                "Mushroom",
                ResourceFamily::from_authored_key("food"),
            )],
        })
        .unwrap();
        let node_catalog = NodeCatalog::from_asset(
            TestNodeCatalogAssetBuilder::new()
                .with_node(fixed_resource_node_asset(
                    "mushroom_patch",
                    "Mushroom Patch",
                    "mushroom_patch",
                    &["mushroom_source"],
                    "mushroom",
                ))
                .build(),
            &resource_catalog,
        )
        .unwrap();

        assert_eq!(
            EconomyPolicy::from_asset(
                EconomyPolicyAsset {
                    node_presentation_families: vec![],
                    ..base_policy_asset()
                },
                &resource_catalog,
                &node_catalog,
            ),
            Err(CatalogLoadError::InvalidDefinition {
                id: "economy policy".into(),
                reason: "missing resource node presentation descriptor for family `mushroom_patch`"
                    .into(),
            })
        );
    }

    #[test]
    fn policy_rejects_unknown_node_placeholder_profiles() {
        let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
            resources: vec![resource_asset(
                "mushroom",
                "Mushroom",
                ResourceFamily::from_authored_key("food"),
            )],
        })
        .unwrap();
        let node_catalog = NodeCatalog::from_asset(
            TestNodeCatalogAssetBuilder::new()
                .with_node(fixed_resource_node_asset(
                    "mushroom_patch",
                    "Mushroom Patch",
                    "mushroom_patch",
                    &["mushroom_source"],
                    "mushroom",
                ))
                .build(),
            &resource_catalog,
        )
        .unwrap();

        let mut asset = base_policy_asset();
        asset.node_presentation_families = vec![ResourceNodePresentationPolicyAsset {
            id: String::from("mushroom_patch"),
            title: ResourceNodePresentationTitle::ResourceNode,
            placeholder_profile: String::from("mystery_profile"),
            forest_stage_profiles: None,
        }];

        assert_eq!(
            EconomyPolicy::from_asset(asset, &resource_catalog, &node_catalog),
            Err(CatalogLoadError::InvalidDefinition {
                id: "mushroom_patch".into(),
                reason: "unknown resource node placeholder profile `mystery_profile`".into(),
            })
        );
    }
}
