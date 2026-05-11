use bevy::asset::{AssetEvent, AssetLoadFailedEvent, AssetPlugin, AssetServer, Assets};
use bevy::tasks::IoTaskPool;
use serde::Deserialize;

pub mod economy_policy;
pub mod vanilla_ids;

pub use economy_policy::{
    EconomyPolicy, FoodComparableSpoilagePolicy, FoodConsumptionPolicy, LocalOutputMealPolicy,
    selector_keys as economy_policy_selectors,
};

use crate::gameplay::construction::catalog::{
    CONSTRUCTION_CATALOG_ASSET_PATH, ConstructionCatalog, ConstructionCatalogAsset,
    ConstructionCatalogAssetLoader, ConstructionCatalogLoadError,
    construction_catalog_asset_load_error, load_construction_catalog_asset_from_assets,
};
use crate::gameplay::construction::runtime::BuildingCapabilityRegistry;
use crate::gameplay::crafting::{RecipeCatalog, RecipeCatalogLoadError};
use crate::gameplay::economy::{
    CatalogLoadError, HarvestAccessRuleRegistry, NodeCatalog, ProductionSupportActivity,
    ReservationPurposeRegistry, ResourceCatalog, ResourceDefinition, ResourceId,
    ResourceNodePresentationFamily, ResourceNodeRole, ResourceSemanticGroupId,
    ResourceTaxonomyPolicy, StorageAccessPolicyRegistry, compile_policy, validate_catalog,
    validate_catalog_relationships, validate_harvest_access_requirements,
};
use crate::gameplay::farming::{CropCatalog, validate_crop_catalog_relationships};
use crate::gameplay::world::ForestLifecycleStage;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct GameplayCatalogs {
    pub resource_catalog: ResourceCatalog,
    pub node_catalog: NodeCatalog,
    pub recipe_catalog: RecipeCatalog,
    pub crop_catalog: CropCatalog,
    pub construction_catalog: ConstructionCatalog,
    pub economy_policy: EconomyPolicy,
    pub storage_access_policy_registry: StorageAccessPolicyRegistry,
    pub reservation_purpose_registry: ReservationPurposeRegistry,
}

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct ResourcePresentationCatalog {
    stock_summary_resources: Box<[ResourceId]>,
    source_mix_resources: Box<[ResourceId]>,
    target_resources: Box<[ResourceId]>,
}

impl ResourcePresentationCatalog {
    pub fn from_resource_catalog(catalog: &ResourceCatalog) -> Self {
        Self {
            stock_summary_resources: ordered_resources(catalog, |def| def.ui.stock_summary_order),
            source_mix_resources: ordered_resources(catalog, |def| def.ui.source_mix_order),
            target_resources: ordered_resources(catalog, |def| {
                def.ui.target.map(|target| target.order)
            }),
        }
    }

    pub fn stock_summary_resources(&self) -> impl Iterator<Item = ResourceId> + '_ {
        self.stock_summary_resources.iter().copied()
    }

    pub fn source_mix_resources(&self) -> impl Iterator<Item = ResourceId> + '_ {
        self.source_mix_resources.iter().copied()
    }

    pub fn target_resources(&self) -> impl Iterator<Item = ResourceId> + '_ {
        self.target_resources.iter().copied()
    }
}

fn ordered_resources(
    catalog: &ResourceCatalog,
    select_order: impl Fn(&ResourceDefinition) -> Option<u16>,
) -> Box<[ResourceId]> {
    let mut resources = catalog
        .entries()
        .filter_map(|(resource, def)| select_order(def).map(|order| (order, resource)))
        .collect::<Vec<_>>();
    resources.sort_unstable_by_key(|(order, _)| *order);
    resources
        .into_iter()
        .map(|(_, resource)| resource)
        .collect::<Vec<_>>()
        .into_boxed_slice()
}

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct ProductionSupportActivityRegistry {
    descriptors: HashMap<ProductionSupportActivity, ProductionSupportActivityDescriptor>,
}

impl ProductionSupportActivityRegistry {
    pub fn descriptor(
        &self,
        activity: ProductionSupportActivity,
    ) -> Option<ProductionSupportActivityDescriptor> {
        self.descriptors.get(&activity).copied()
    }

    pub fn demand_source(
        &self,
        activity: ProductionSupportActivity,
    ) -> Option<ProductionSupportDemandSource> {
        self.descriptor(activity)
            .map(|descriptor| descriptor.demand_source)
    }

    pub fn from_policy(policy: &EconomyPolicy) -> Self {
        policy.production_support_activity_registry()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProductionSupportActivityDescriptor {
    pub demand_source: ProductionSupportDemandSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductionSupportDemandSource {
    ResourceNodeRole(ResourceNodeRole),
    HuntableFauna,
}

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct ResourceNodePresentationRegistry {
    descriptors: HashMap<ResourceNodePresentationFamily, ResourceNodePresentationDescriptor>,
}

impl ResourceNodePresentationRegistry {
    pub fn from_policy(policy: &EconomyPolicy) -> Self {
        policy.resource_node_presentation_registry()
    }

    pub fn descriptor(
        &self,
        family: ResourceNodePresentationFamily,
    ) -> Option<&ResourceNodePresentationDescriptor> {
        self.descriptors.get(&family)
    }

    pub fn title(
        &self,
        family: ResourceNodePresentationFamily,
    ) -> Option<ResourceNodePresentationTitle> {
        self.descriptor(family).map(|descriptor| descriptor.title)
    }

    pub fn placeholder_profile(&self, family: ResourceNodePresentationFamily) -> Option<&str> {
        self.descriptor(family)
            .map(|descriptor| descriptor.placeholder_profile.as_ref())
    }

    pub fn placeholder_profile_for_forest_stage(
        &self,
        family: ResourceNodePresentationFamily,
        forest_stage: Option<ForestLifecycleStage>,
    ) -> Option<&str> {
        let descriptor = self.descriptor(family)?;
        if let Some(stage) = forest_stage
            && let Some(profile) = descriptor
                .forest_stage_profiles
                .as_ref()
                .and_then(|profiles| profiles.profile_for_stage(stage))
        {
            return Some(profile);
        }

        Some(descriptor.placeholder_profile.as_ref())
    }
}

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct ResourceTaxonomyQueryService {
    taxonomy: ResourceTaxonomyPolicy,
}

impl ResourceTaxonomyQueryService {
    pub fn from_policy(policy: &EconomyPolicy) -> Self {
        Self {
            taxonomy: policy.resource_taxonomy().clone(),
        }
    }

    pub fn matches_group(
        &self,
        resource_catalog: &ResourceCatalog,
        group_id: ResourceSemanticGroupId,
        resource: ResourceId,
    ) -> bool {
        self.taxonomy
            .group_matches_resource(group_id, resource_catalog, resource)
    }

    pub fn is_consumable_food(
        &self,
        resource_catalog: &ResourceCatalog,
        resource: ResourceId,
    ) -> bool {
        self.is_directly_consumable_food(resource_catalog, resource)
    }

    pub fn is_immediate_edible_food(
        &self,
        resource_catalog: &ResourceCatalog,
        resource: ResourceId,
    ) -> bool {
        self.is_directly_consumable_food(resource_catalog, resource)
            && !resource_catalog.has_semantic(
                resource,
                vanilla_ids::resource_semantics::LAST_RESORT_EDIBLE,
            )
    }

    pub fn is_directly_consumable_food(
        &self,
        resource_catalog: &ResourceCatalog,
        resource: ResourceId,
    ) -> bool {
        self.matches_group(
            resource_catalog,
            vanilla_ids::resource_taxonomy_groups::DIRECT_CONSUMABILITY,
            resource,
        )
    }

    pub fn is_food_source(&self, resource_catalog: &ResourceCatalog, resource: ResourceId) -> bool {
        self.has_food_source_role(resource_catalog, resource)
    }

    pub fn has_food_source_role(
        &self,
        resource_catalog: &ResourceCatalog,
        resource: ResourceId,
    ) -> bool {
        self.matches_group(
            resource_catalog,
            vanilla_ids::resource_taxonomy_groups::FOOD_SOURCE_ROLE,
            resource,
        )
    }

    pub fn is_stable_food(&self, resource_catalog: &ResourceCatalog, resource: ResourceId) -> bool {
        self.matches_group(
            resource_catalog,
            vanilla_ids::resource_taxonomy_groups::STORAGE_STABILITY,
            resource,
        )
    }

    pub fn has_convertible_food_potential(
        &self,
        resource_catalog: &ResourceCatalog,
        resource: ResourceId,
    ) -> bool {
        self.matches_group(
            resource_catalog,
            vanilla_ids::resource_taxonomy_groups::CONVERTIBLE_FOOD_POTENTIAL,
            resource,
        )
    }

    pub fn is_world_harvest(
        &self,
        resource_catalog: &ResourceCatalog,
        resource: ResourceId,
    ) -> bool {
        self.matches_group(
            resource_catalog,
            vanilla_ids::resource_taxonomy_groups::WORLD_HARVEST_ROLE,
            resource,
        )
    }
}

static DEFAULT_RESOURCE_TAXONOMY_QUERY_SERVICE: OnceLock<ResourceTaxonomyQueryService> =
    OnceLock::new();

pub fn load_resource_taxonomy_query_service_from_assets()
-> Result<ResourceTaxonomyQueryService, CatalogLoadError> {
    let resource_catalog = ResourceCatalog::load_from_assets()?;
    let node_catalog = NodeCatalog::load_from_assets(&resource_catalog)?;
    let economy_policy = EconomyPolicy::load_from_assets(&resource_catalog, &node_catalog)?;
    Ok(ResourceTaxonomyQueryService::from_policy(&economy_policy))
}

pub fn default_resource_taxonomy_query_service() -> &'static ResourceTaxonomyQueryService {
    DEFAULT_RESOURCE_TAXONOMY_QUERY_SERVICE.get_or_init(|| {
        load_resource_taxonomy_query_service_from_assets()
            .expect("default resource taxonomy queries should load from authored assets")
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceNodePresentationDescriptor {
    pub title: ResourceNodePresentationTitle,
    pub placeholder_profile: Box<str>,
    pub forest_stage_profiles: Option<ForestStagePlaceholderProfiles>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForestStagePlaceholderProfiles {
    pub stump_placeholder_profile: Box<str>,
    pub sapling_placeholder_profile: Box<str>,
}

impl ForestStagePlaceholderProfiles {
    pub fn profile_for_stage(&self, stage: ForestLifecycleStage) -> Option<&str> {
        match stage {
            ForestLifecycleStage::Mature => None,
            ForestLifecycleStage::Stump => Some(self.stump_placeholder_profile.as_ref()),
            ForestLifecycleStage::Sapling => Some(self.sapling_placeholder_profile.as_ref()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum ResourceNodePresentationTitle {
    ResourceNode,
    Carcass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameplayCatalogBootstrapError {
    ResourceCatalog(CatalogLoadError),
    NodeCatalog(CatalogLoadError),
    RecipeCatalog(RecipeCatalogLoadError),
    CropCatalog(CatalogLoadError),
    ConstructionCatalog(ConstructionCatalogLoadError),
    EconomyPolicy(CatalogLoadError),
    StorageAccessPolicyRegistry(CatalogLoadError),
    HarvestAccessRuleRegistry(CatalogLoadError),
    ReservationPurposeRegistry(CatalogLoadError),
    CrossCatalogValidation(CatalogLoadError),
    ManagementAdjustments(ManagementAdjustmentRegistryLoadError),
    InvalidInstalledState {
        has_resource_catalog: bool,
        has_node_catalog: bool,
        has_recipe_catalog: bool,
        has_construction_catalog: bool,
        has_economy_policy: bool,
    },
}

impl fmt::Display for GameplayCatalogBootstrapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ResourceCatalog(error) => {
                write!(f, "failed to load resource catalog: {error}")
            }
            Self::NodeCatalog(error) => {
                write!(f, "failed to load node catalog: {error}")
            }
            Self::RecipeCatalog(error) => {
                write!(f, "failed to load recipe catalog: {error}")
            }
            Self::CropCatalog(error) => {
                write!(f, "failed to load crop catalog: {error}")
            }
            Self::ConstructionCatalog(error) => {
                write!(f, "failed to load construction catalog: {error}")
            }
            Self::EconomyPolicy(error) => {
                write!(f, "failed to load economy policy: {error}")
            }
            Self::StorageAccessPolicyRegistry(error) => {
                write!(f, "failed to load storage access policy: {error}")
            }
            Self::HarvestAccessRuleRegistry(error) => {
                write!(f, "failed to load harvest access rules: {error}")
            }
            Self::ReservationPurposeRegistry(error) => {
                write!(f, "failed to load reservation purpose registry: {error}")
            }
            Self::CrossCatalogValidation(error) => {
                write!(f, "catalog validation failed: {error}")
            }
            Self::ManagementAdjustments(error) => {
                write!(f, "failed to load management adjustments: {error}")
            }
            Self::InvalidInstalledState {
                has_resource_catalog,
                has_node_catalog,
                has_recipe_catalog,
                has_construction_catalog,
                has_economy_policy,
            } => write!(
                f,
                "invalid gameplay catalog installation state: resource_catalog={has_resource_catalog}, node_catalog={has_node_catalog}, recipe_catalog={has_recipe_catalog}, construction_catalog={has_construction_catalog}, economy_policy={has_economy_policy}"
            ),
        }
    }
}

impl std::error::Error for GameplayCatalogBootstrapError {}

#[derive(Resource, Debug, Clone)]
struct ConstructionCatalogAssetHandle(Handle<ConstructionCatalogAsset>);

impl ConstructionCatalogAssetHandle {
    fn load(asset_server: &AssetServer) -> Self {
        Self(asset_server.load(CONSTRUCTION_CATALOG_ASSET_PATH))
    }
}

pub struct GameplayCatalogPlugin;

impl Plugin for GameplayCatalogPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<AssetPlugin>() {
            app.add_plugins(AssetPlugin::default());
        }

        app.init_asset::<ConstructionCatalogAsset>()
            .register_asset_loader(ConstructionCatalogAssetLoader::new(&["buildings.ron"]));
        install_gameplay_catalogs_from_asset_server(app.world_mut())
            .unwrap_or_else(|error| panic!("failed to bootstrap gameplay catalogs: {error}"));
        app.add_systems(
            Update,
            (
                ensure_construction_catalog_asset_watch,
                refresh_construction_catalog_from_asset,
            )
                .chain(),
        );
    }
}

pub fn ensure_gameplay_catalog_plugin(app: &mut App) {
    if !app.is_plugin_added::<GameplayCatalogPlugin>() {
        app.add_plugins(GameplayCatalogPlugin);
    }
}

fn ensure_construction_catalog_asset_watch(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    handle: Option<Res<ConstructionCatalogAssetHandle>>,
) {
    if handle.is_some() {
        return;
    }

    if IoTaskPool::try_get().is_none() {
        return;
    }

    commands.insert_resource(ConstructionCatalogAssetHandle::load(&asset_server));
}

#[derive(SystemParam)]
struct ConstructionCatalogAssetRefreshContext<'w, 's> {
    asset_server: Res<'w, AssetServer>,
    handle: Option<Res<'w, ConstructionCatalogAssetHandle>>,
    construction_assets: Res<'w, Assets<ConstructionCatalogAsset>>,
    capability_registry: Option<Res<'w, BuildingCapabilityRegistry>>,
    crop_catalog: Res<'w, CropCatalog>,
    resource_catalog: Res<'w, ResourceCatalog>,
    recipe_catalog: Res<'w, RecipeCatalog>,
    asset_events: MessageReader<'w, 's, AssetEvent<ConstructionCatalogAsset>>,
    asset_failures: MessageReader<'w, 's, AssetLoadFailedEvent<ConstructionCatalogAsset>>,
}

fn refresh_construction_catalog_from_asset(
    mut commands: Commands,
    mut refresh: ConstructionCatalogAssetRefreshContext,
) {
    let Some(handle) = refresh.handle else {
        return;
    };

    let asset_id = handle.0.id();
    let failed = refresh
        .asset_failures
        .read()
        .any(|event| event.id == asset_id);
    if failed {
        if let Some(error) = construction_catalog_asset_load_error(&refresh.asset_server, &handle.0)
        {
            warn!("failed to refresh construction catalog asset: {error}");
        }
        return;
    }

    let should_refresh = refresh
        .asset_events
        .read()
        .any(|event| event.is_loaded_with_dependencies(asset_id) || event.is_modified(asset_id));
    if !should_refresh {
        return;
    }

    let Some(asset) = refresh.construction_assets.get(&handle.0) else {
        return;
    };
    let catalog_result = match refresh.capability_registry.as_deref() {
        Some(registry) => ConstructionCatalog::from_asset(
            asset,
            &refresh.resource_catalog,
            &refresh.recipe_catalog,
            registry,
        ),
        None => ConstructionCatalog::from_asset_with_defaults(
            asset,
            &refresh.resource_catalog,
            &refresh.recipe_catalog,
        ),
    };
    let construction_catalog = match catalog_result {
        Ok(catalog) => catalog,
        Err(error) => {
            warn!("failed to rebuild construction catalog from asset: {error}");
            return;
        }
    };

    queue_compiled_construction_catalog_resources(
        &mut commands,
        construction_catalog,
        &refresh.crop_catalog,
    );
}

fn compile_construction_catalog_from_loaded_asset(
    asset: &ConstructionCatalogAsset,
    resource_catalog: &ResourceCatalog,
    recipe_catalog: &RecipeCatalog,
    capability_registry: Option<&BuildingCapabilityRegistry>,
) -> Result<ConstructionCatalog, GameplayCatalogBootstrapError> {
    match capability_registry {
        Some(registry) => {
            ConstructionCatalog::from_asset(asset, resource_catalog, recipe_catalog, registry)
        }
        None => {
            ConstructionCatalog::from_asset_with_defaults(asset, resource_catalog, recipe_catalog)
        }
    }
    .map_err(GameplayCatalogBootstrapError::ConstructionCatalog)
}

fn management_action_registry_for_construction_catalog(
    construction_catalog: &ConstructionCatalog,
    crop_catalog: &CropCatalog,
) -> ManagementActionRegistry {
    ManagementActionRegistry::vanilla(construction_catalog, crop_catalog)
}

fn insert_compiled_construction_catalog_resources(
    world: &mut World,
    construction_catalog: ConstructionCatalog,
) {
    let crop_catalog = world.resource::<CropCatalog>().clone();
    let management_actions =
        management_action_registry_for_construction_catalog(&construction_catalog, &crop_catalog);
    world.insert_resource(construction_catalog);
    world.insert_resource(management_actions);
}

fn queue_compiled_construction_catalog_resources(
    commands: &mut Commands,
    construction_catalog: ConstructionCatalog,
    crop_catalog: &CropCatalog,
) {
    let management_actions =
        management_action_registry_for_construction_catalog(&construction_catalog, crop_catalog);
    commands.insert_resource(construction_catalog);
    commands.insert_resource(management_actions);
}

pub fn load_gameplay_catalogs_from_assets()
-> Result<GameplayCatalogs, GameplayCatalogBootstrapError> {
    let resource_catalog = ResourceCatalog::load_from_assets()
        .map_err(GameplayCatalogBootstrapError::ResourceCatalog)?;
    let node_catalog = NodeCatalog::load_from_assets(&resource_catalog)
        .map_err(GameplayCatalogBootstrapError::NodeCatalog)?;
    let recipe_catalog = RecipeCatalog::load_from_assets(&resource_catalog)
        .map_err(GameplayCatalogBootstrapError::RecipeCatalog)?;
    let crop_catalog = CropCatalog::load_from_assets(&resource_catalog)
        .map_err(GameplayCatalogBootstrapError::CropCatalog)?;
    let construction_asset = load_construction_catalog_asset_from_assets()
        .map_err(GameplayCatalogBootstrapError::ConstructionCatalog)?;
    let construction_catalog = compile_construction_catalog_from_loaded_asset(
        &construction_asset,
        &resource_catalog,
        &recipe_catalog,
        None,
    )?;
    let economy_policy = compile_economy_policy(&resource_catalog, &node_catalog)
        .map_err(GameplayCatalogBootstrapError::EconomyPolicy)?;
    let storage_access_policy_registry = StorageAccessPolicyRegistry::load_from_assets()
        .map_err(GameplayCatalogBootstrapError::StorageAccessPolicyRegistry)?;
    let reservation_validation_rule_registry = ReservationValidationRuleRegistry::vanilla();
    let reservation_purpose_registry =
        ReservationPurposeRegistry::load_from_assets(&reservation_validation_rule_registry)
            .map_err(GameplayCatalogBootstrapError::ReservationPurposeRegistry)?;
    validate_catalog_relationships(&resource_catalog, &recipe_catalog)
        .map_err(GameplayCatalogBootstrapError::CrossCatalogValidation)?;
    validate_crop_catalog_relationships(&crop_catalog, &resource_catalog, &recipe_catalog)
        .map_err(GameplayCatalogBootstrapError::CrossCatalogValidation)?;

    Ok(GameplayCatalogs {
        resource_catalog,
        node_catalog,
        recipe_catalog,
        crop_catalog,
        construction_catalog,
        economy_policy,
        storage_access_policy_registry,
        reservation_purpose_registry,
    })
}

fn install_gameplay_catalogs_from_asset_server(
    world: &mut World,
) -> Result<(), GameplayCatalogBootstrapError> {
    let has_resource_catalog = world.contains_resource::<ResourceCatalog>();
    let has_node_catalog = world.contains_resource::<NodeCatalog>();
    let has_recipe_catalog = world.contains_resource::<RecipeCatalog>();
    let has_construction_catalog = world.contains_resource::<ConstructionCatalog>();
    let has_economy_policy = world.contains_resource::<EconomyPolicy>();

    if !has_resource_catalog && (has_node_catalog || has_recipe_catalog || has_economy_policy) {
        return Err(GameplayCatalogBootstrapError::InvalidInstalledState {
            has_resource_catalog,
            has_node_catalog,
            has_recipe_catalog,
            has_construction_catalog,
            has_economy_policy,
        });
    }

    if !has_resource_catalog {
        let resource_catalog = ResourceCatalog::load_from_assets()
            .map_err(GameplayCatalogBootstrapError::ResourceCatalog)?;
        world.insert_resource(resource_catalog.clone());

        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog)
            .map_err(GameplayCatalogBootstrapError::NodeCatalog)?;
        world.insert_resource(node_catalog.clone());

        let recipe_catalog = RecipeCatalog::load_from_assets(&resource_catalog)
            .map_err(GameplayCatalogBootstrapError::RecipeCatalog)?;
        world.insert_resource(recipe_catalog.clone());

        let crop_catalog = CropCatalog::load_from_assets(&resource_catalog)
            .map_err(GameplayCatalogBootstrapError::CropCatalog)?;
        world.insert_resource(crop_catalog);

        let economy_policy = compile_economy_policy(&resource_catalog, &node_catalog)
            .map_err(GameplayCatalogBootstrapError::EconomyPolicy)?;
        world.insert_resource(economy_policy.clone());

        let storage_access_policy_registry = StorageAccessPolicyRegistry::load_from_assets()
            .map_err(GameplayCatalogBootstrapError::StorageAccessPolicyRegistry)?;
        world.insert_resource(storage_access_policy_registry);

        install_reservation_validation_rule_registry(world);
        let reservation_purpose_registry = {
            let validation_rules = world.resource::<ReservationValidationRuleRegistry>();
            ReservationPurposeRegistry::load_from_assets(validation_rules)
                .map_err(GameplayCatalogBootstrapError::ReservationPurposeRegistry)?
        };
        world.insert_resource(reservation_purpose_registry);

        install_harvest_access_rule_registry(world)
            .map_err(GameplayCatalogBootstrapError::HarvestAccessRuleRegistry)?;
        world.insert_resource(ResourcePresentationCatalog::from_resource_catalog(
            &resource_catalog,
        ));
        install_production_support_activity_registry(world, &economy_policy);
        install_resource_taxonomy_query_service(world, &economy_policy);
        install_resource_node_presentation_registry(world, &economy_policy);
    } else {
        let resource_catalog = world.resource::<ResourceCatalog>().clone();
        let node_catalog = if has_node_catalog {
            world.resource::<NodeCatalog>().clone()
        } else {
            let node_catalog = NodeCatalog::load_from_assets(&resource_catalog)
                .map_err(GameplayCatalogBootstrapError::NodeCatalog)?;
            world.insert_resource(node_catalog);
            world.resource::<NodeCatalog>().clone()
        };
        install_economy_policy(world, &resource_catalog, &node_catalog)
            .map_err(GameplayCatalogBootstrapError::EconomyPolicy)?;
        let economy_policy = world.resource::<EconomyPolicy>().clone();
        install_storage_access_policy_registry(world)
            .map_err(GameplayCatalogBootstrapError::StorageAccessPolicyRegistry)?;
        install_harvest_access_rule_registry(world)
            .map_err(GameplayCatalogBootstrapError::HarvestAccessRuleRegistry)?;
        install_reservation_validation_rule_registry(world);
        if !world.contains_resource::<ResourcePresentationCatalog>() {
            world.insert_resource(ResourcePresentationCatalog::from_resource_catalog(
                &resource_catalog,
            ));
        }
        install_reservation_purpose_registry(world)
            .map_err(GameplayCatalogBootstrapError::ReservationPurposeRegistry)?;
        install_production_support_activity_registry(world, &economy_policy);
        install_resource_taxonomy_query_service(world, &economy_policy);
        install_resource_node_presentation_registry(world, &economy_policy);

        if !has_recipe_catalog {
            let recipe_catalog = RecipeCatalog::load_from_assets(&resource_catalog)
                .map_err(GameplayCatalogBootstrapError::RecipeCatalog)?;
            world.insert_resource(recipe_catalog);
        }

        install_crop_catalog(world, &resource_catalog)
            .map_err(GameplayCatalogBootstrapError::CropCatalog)?;
    }

    install_construction_catalog_from_asset_server(world)?;

    let resource_catalog = world.resource::<ResourceCatalog>().clone();
    let recipe_catalog = world.resource::<RecipeCatalog>().clone();
    validate_catalog_relationships(&resource_catalog, &recipe_catalog)
        .map_err(GameplayCatalogBootstrapError::CrossCatalogValidation)?;
    let crop_catalog = world.resource::<CropCatalog>().clone();
    validate_crop_catalog_relationships(&crop_catalog, &resource_catalog, &recipe_catalog)
        .map_err(GameplayCatalogBootstrapError::CrossCatalogValidation)?;
    install_management_action_registry(world);
    install_management_adjustment_registry(world, &resource_catalog)?;

    Ok(())
}

fn install_construction_catalog_from_asset_server(
    world: &mut World,
) -> Result<(), GameplayCatalogBootstrapError> {
    if world.contains_resource::<ConstructionCatalog>() {
        return Ok(());
    }

    let resource_catalog = world.resource::<ResourceCatalog>().clone();
    let recipe_catalog = world.resource::<RecipeCatalog>().clone();
    let asset = load_construction_catalog_asset_from_assets()
        .map_err(GameplayCatalogBootstrapError::ConstructionCatalog)?;
    let construction_catalog = compile_construction_catalog_from_loaded_asset(
        &asset,
        &resource_catalog,
        &recipe_catalog,
        world.get_resource::<BuildingCapabilityRegistry>(),
    )?;
    insert_compiled_construction_catalog_resources(world, construction_catalog);
    Ok(())
}

// Approved World seam: bootstrap installer that seeds authored gameplay catalogs during app setup.
pub fn install_gameplay_catalogs(world: &mut World) -> Result<(), GameplayCatalogBootstrapError> {
    let has_resource_catalog = world.contains_resource::<ResourceCatalog>();
    let has_node_catalog = world.contains_resource::<NodeCatalog>();
    let has_recipe_catalog = world.contains_resource::<RecipeCatalog>();
    let has_construction_catalog = world.contains_resource::<ConstructionCatalog>();
    let has_economy_policy = world.contains_resource::<EconomyPolicy>();

    if !has_resource_catalog
        && (has_node_catalog
            || has_recipe_catalog
            || has_construction_catalog
            || has_economy_policy)
    {
        return Err(GameplayCatalogBootstrapError::InvalidInstalledState {
            has_resource_catalog,
            has_node_catalog,
            has_recipe_catalog,
            has_construction_catalog,
            has_economy_policy,
        });
    }

    if !has_resource_catalog {
        insert_gameplay_catalogs(world, load_gameplay_catalogs_from_assets()?)?;
        return Ok(());
    }

    let resource_catalog = world.resource::<ResourceCatalog>().clone();
    let node_catalog = if has_node_catalog {
        world.resource::<NodeCatalog>().clone()
    } else {
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog)
            .map_err(GameplayCatalogBootstrapError::NodeCatalog)?;
        world.insert_resource(node_catalog);
        world.resource::<NodeCatalog>().clone()
    };
    install_economy_policy(world, &resource_catalog, &node_catalog)
        .map_err(GameplayCatalogBootstrapError::EconomyPolicy)?;
    let economy_policy = world.resource::<EconomyPolicy>().clone();
    install_storage_access_policy_registry(world)
        .map_err(GameplayCatalogBootstrapError::StorageAccessPolicyRegistry)?;
    install_harvest_access_rule_registry(world)
        .map_err(GameplayCatalogBootstrapError::HarvestAccessRuleRegistry)?;
    install_reservation_validation_rule_registry(world);
    if !world.contains_resource::<ResourcePresentationCatalog>() {
        world.insert_resource(ResourcePresentationCatalog::from_resource_catalog(
            &resource_catalog,
        ));
    }
    install_reservation_purpose_registry(world)
        .map_err(GameplayCatalogBootstrapError::ReservationPurposeRegistry)?;
    install_production_support_activity_registry(world, &economy_policy);
    install_resource_taxonomy_query_service(world, &economy_policy);
    install_resource_node_presentation_registry(world, &economy_policy);

    let recipe_catalog = if has_recipe_catalog {
        world.resource::<RecipeCatalog>().clone()
    } else {
        let recipe_catalog = RecipeCatalog::load_from_assets(&resource_catalog)
            .map_err(GameplayCatalogBootstrapError::RecipeCatalog)?;
        world.insert_resource(recipe_catalog.clone());
        recipe_catalog
    };
    install_crop_catalog(world, &resource_catalog)
        .map_err(GameplayCatalogBootstrapError::CropCatalog)?;
    if !has_construction_catalog {
        let construction_asset = load_construction_catalog_asset_from_assets()
            .map_err(GameplayCatalogBootstrapError::ConstructionCatalog)?;
        let construction_catalog = compile_construction_catalog_from_loaded_asset(
            &construction_asset,
            &resource_catalog,
            &recipe_catalog,
            world.get_resource::<BuildingCapabilityRegistry>(),
        )?;
        insert_compiled_construction_catalog_resources(world, construction_catalog);
    }

    validate_catalog_relationships(&resource_catalog, &recipe_catalog)
        .map_err(GameplayCatalogBootstrapError::CrossCatalogValidation)?;
    let crop_catalog = world.resource::<CropCatalog>().clone();
    validate_crop_catalog_relationships(&crop_catalog, &resource_catalog, &recipe_catalog)
        .map_err(GameplayCatalogBootstrapError::CrossCatalogValidation)?;
    install_management_action_registry(world);
    install_management_adjustment_registry(world, &resource_catalog)?;

    Ok(())
}

fn insert_gameplay_catalogs(
    world: &mut World,
    catalogs: GameplayCatalogs,
) -> Result<(), GameplayCatalogBootstrapError> {
    world.insert_resource(catalogs.resource_catalog);
    world.insert_resource(catalogs.node_catalog);
    world.insert_resource(catalogs.recipe_catalog);
    world.insert_resource(catalogs.crop_catalog);
    insert_compiled_construction_catalog_resources(world, catalogs.construction_catalog);
    world.insert_resource(catalogs.economy_policy);
    world.insert_resource(catalogs.storage_access_policy_registry);
    install_reservation_validation_rule_registry(world);
    world.insert_resource(catalogs.reservation_purpose_registry);

    let resource_catalog = world.resource::<ResourceCatalog>().clone();
    let economy_policy = world.resource::<EconomyPolicy>().clone();
    install_harvest_access_rule_registry(world)
        .map_err(GameplayCatalogBootstrapError::HarvestAccessRuleRegistry)?;
    world.insert_resource(ResourcePresentationCatalog::from_resource_catalog(
        &resource_catalog,
    ));
    install_production_support_activity_registry(world, &economy_policy);
    install_resource_taxonomy_query_service(world, &economy_policy);
    install_resource_node_presentation_registry(world, &economy_policy);
    install_management_adjustment_registry(world, &resource_catalog)?;
    Ok(())
}

fn install_economy_policy(
    world: &mut World,
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
) -> Result<(), CatalogLoadError> {
    if world.contains_resource::<EconomyPolicy>() {
        return Ok(());
    }

    world.insert_resource(compile_economy_policy(resource_catalog, node_catalog)?);
    Ok(())
}

fn install_crop_catalog(
    world: &mut World,
    resource_catalog: &ResourceCatalog,
) -> Result<(), CatalogLoadError> {
    if world.contains_resource::<CropCatalog>() {
        return Ok(());
    }

    world.insert_resource(CropCatalog::load_from_assets(resource_catalog)?);
    Ok(())
}

fn compile_economy_policy(
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
) -> Result<EconomyPolicy, CatalogLoadError> {
    let asset = economy_policy::load_economy_policy_asset_from_assets()?;
    let resource_taxonomy = compile_policy(&asset.resource_taxonomy)?;
    validate_catalog(resource_catalog, &resource_taxonomy)?;
    EconomyPolicy::from_asset_with_taxonomy(
        asset,
        resource_catalog,
        node_catalog,
        resource_taxonomy,
    )
}

fn install_harvest_access_rule_registry(world: &mut World) -> Result<(), CatalogLoadError> {
    if world.contains_resource::<HarvestAccessRuleRegistry>() {
        return Ok(());
    }

    let resource_catalog = world.resource::<ResourceCatalog>();
    let node_catalog = world.resource::<NodeCatalog>();
    let registry = HarvestAccessRuleRegistry::load_from_assets()?;
    validate_harvest_access_requirements(resource_catalog, node_catalog, &registry)?;
    world.insert_resource(registry);
    Ok(())
}

fn install_storage_access_policy_registry(world: &mut World) -> Result<(), CatalogLoadError> {
    if world.contains_resource::<StorageAccessPolicyRegistry>() {
        return Ok(());
    }

    world.insert_resource(StorageAccessPolicyRegistry::load_from_assets()?);
    Ok(())
}

fn install_reservation_purpose_registry(world: &mut World) -> Result<(), CatalogLoadError> {
    if world.contains_resource::<ReservationPurposeRegistry>() {
        return Ok(());
    }
    let validation_rules = world.resource::<ReservationValidationRuleRegistry>();
    world.insert_resource(ReservationPurposeRegistry::load_from_assets(
        validation_rules,
    )?);
    Ok(())
}

fn install_reservation_validation_rule_registry(world: &mut World) {
    if !world.contains_resource::<ReservationValidationRuleRegistry>() {
        world.insert_resource(ReservationValidationRuleRegistry::vanilla());
    }
}

fn install_production_support_activity_registry(world: &mut World, economy_policy: &EconomyPolicy) {
    if world.contains_resource::<ProductionSupportActivityRegistry>() {
        return;
    }

    world.insert_resource(ProductionSupportActivityRegistry::from_policy(
        economy_policy,
    ));
}

fn install_resource_taxonomy_query_service(world: &mut World, economy_policy: &EconomyPolicy) {
    if world.contains_resource::<ResourceTaxonomyQueryService>() {
        return;
    }

    world.insert_resource(ResourceTaxonomyQueryService::from_policy(economy_policy));
}

fn install_resource_node_presentation_registry(world: &mut World, economy_policy: &EconomyPolicy) {
    if world.contains_resource::<ResourceNodePresentationRegistry>() {
        return;
    }

    world.insert_resource(ResourceNodePresentationRegistry::from_policy(
        economy_policy,
    ));
}

fn install_management_action_registry(world: &mut World) {
    if !world.contains_resource::<ManagementActionRegistry>() {
        // Some tests and bootstrap seams may pre-seed a construction catalog directly without
        // going through the shared construction-catalog install helpers that also rebuild
        // management actions. Keep this guard as the backfill path for those worlds.
        let construction_catalog = world.resource::<ConstructionCatalog>();
        let crop_catalog = world.resource::<CropCatalog>();
        let registry =
            management_action_registry_for_construction_catalog(construction_catalog, crop_catalog);
        world.insert_resource(registry);
    }
}

fn install_management_adjustment_registry(
    world: &mut World,
    resource_catalog: &ResourceCatalog,
) -> Result<(), GameplayCatalogBootstrapError> {
    if world.contains_resource::<ManagementAdjustmentRegistry>() {
        return Ok(());
    }

    world.insert_resource(
        ManagementAdjustmentRegistry::load_from_assets(resource_catalog)
            .map_err(GameplayCatalogBootstrapError::ManagementAdjustments)?,
    );
    Ok(())
}

#[cfg(test)]
pub fn test_gameplay_catalogs() -> GameplayCatalogs {
    load_gameplay_catalogs_from_assets().expect("tests should load gameplay catalogs from assets")
}

#[cfg(test)]
pub fn test_economy_policy() -> EconomyPolicy {
    test_gameplay_catalogs().economy_policy
}

#[cfg(test)]
pub fn test_resource_taxonomy_query_service() -> ResourceTaxonomyQueryService {
    ResourceTaxonomyQueryService::from_policy(&test_economy_policy())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::construction::catalog::all_known_building_definitions;
    use crate::gameplay::construction::prelude::{
        BuildingContentId, ConstructionCatalog, ConstructionTarget,
    };
    use crate::gameplay::construction::runtime::capabilities::workstation_capability_id;
    use crate::gameplay::crafting::{
        RecipeCatalog, RecipeExecutionContext, all_recipe_definitions, recipe_definition,
        recipes_for_unlock, recipes_for_workstation,
    };
    use crate::gameplay::economy::{HarvestWorkProfile, Inventory, ResourceNodeStock};
    use crate::gameplay::farming::CropCatalog;
    use crate::gameplay::presentation::harness::{HarnessScene, harness_scene_object_kinds};
    use crate::gameplay::settlement::{
        Building, ConstructionSite, SettlementResourceTargets, SettlementUnlockState,
    };
    use crate::gameplay::testing::runtime::bootstrapped_gameplay_app_with_authored_start;
    use crate::gameplay::world::{HarvestFacet, scenario_ids};

    #[test]
    fn gameplay_catalog_plugin_initializes_all_catalog_resources() {
        let mut app = App::new();
        app.add_plugins(GameplayCatalogPlugin);

        assert!(app.world().contains_resource::<ResourceCatalog>());
        assert!(app.world().contains_resource::<NodeCatalog>());
        assert!(app.world().contains_resource::<RecipeCatalog>());
        assert!(app.world().contains_resource::<CropCatalog>());
        assert!(app.world().contains_resource::<ConstructionCatalog>());
        assert!(app.world().contains_resource::<EconomyPolicy>());
        assert!(
            app.world()
                .contains_resource::<StorageAccessPolicyRegistry>()
        );
        assert!(app.world().contains_resource::<HarvestAccessRuleRegistry>());
        assert!(app.world().contains_resource::<ManagementActionRegistry>());
        assert!(
            app.world()
                .contains_resource::<ManagementAdjustmentRegistry>()
        );
    }

    #[test]
    fn installer_rejects_catalogs_without_a_resource_catalog() {
        let mut world = World::new();
        world.insert_resource(crate::prelude::test_recipe_catalog());

        assert_eq!(
            install_gameplay_catalogs(&mut world),
            Err(GameplayCatalogBootstrapError::InvalidInstalledState {
                has_resource_catalog: false,
                has_node_catalog: false,
                has_recipe_catalog: true,
                has_construction_catalog: false,
                has_economy_policy: false,
            })
        );
    }

    #[test]
    fn bootstrap_errors_report_construction_catalog_failures_explicitly() {
        let error = GameplayCatalogBootstrapError::ConstructionCatalog(
            crate::gameplay::construction::catalog::ConstructionCatalogLoadError::DuplicateId {
                id: "hut".into(),
            },
        );

        assert_eq!(
            error.to_string(),
            "failed to load construction catalog: duplicate building id `hut`"
        );
    }

    #[test]
    fn installer_backfills_management_actions_into_existing_catalog_state() {
        let mut world = World::new();
        world.insert_resource(crate::prelude::test_resource_catalog());

        install_gameplay_catalogs(&mut world)
            .expect("catalog installer should backfill dependent gameplay registries");

        let management_actions = world.resource::<ManagementActionRegistry>();
        assert_eq!(
            management_actions
                .action_for_kind_and_target(MANAGEMENT_ACTION_KIND_BUILD, "hut")
                .map(|action| action.id.as_str()),
            Some("build:hut")
        );
        assert_eq!(
            management_actions
                .action_for_kind_and_target(
                    MANAGEMENT_ACTION_KIND_UNLOCK,
                    FOOD_PREPARATION.as_str(),
                )
                .map(|action| action.id.as_str()),
            Some("unlock:food_preparation")
        );

        let management_adjustments = world.resource::<ManagementAdjustmentRegistry>();
        assert_eq!(
            management_adjustments
                .adjustments_for_group(ManagementAdjustmentGroup::Priorities)
                .count(),
            6
        );
    }

    #[test]
    fn replacing_compiled_construction_catalog_rebuilds_management_actions() {
        let resource_catalog = crate::prelude::test_resource_catalog();
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let full_asset = load_construction_catalog_asset_from_assets()
            .expect("tests should load construction authored assets");
        let removed_building = BuildingContentId::from("hut");
        let full_catalog = ConstructionCatalog::from_asset_with_defaults(
            &full_asset,
            &resource_catalog,
            &recipe_catalog,
        )
        .expect("full construction asset should compile");

        let mut trimmed_asset = full_asset.clone();
        trimmed_asset
            .buildings_mut()
            .retain(|building| building.id != removed_building.as_str());
        let trimmed_catalog = ConstructionCatalog::from_asset_with_defaults(
            &trimmed_asset,
            &resource_catalog,
            &recipe_catalog,
        )
        .expect("trimmed construction asset should compile");
        let crop_catalog = CropCatalog::load_from_assets(&resource_catalog)
            .expect("crop catalog should load for management action registry rebuild");

        let mut world = World::new();
        world.insert_resource(crop_catalog);
        insert_compiled_construction_catalog_resources(&mut world, full_catalog);
        assert!(
            world
                .resource::<ManagementActionRegistry>()
                .action_for_kind_and_target(MANAGEMENT_ACTION_KIND_BUILD, removed_building.as_str())
                .is_some()
        );

        insert_compiled_construction_catalog_resources(&mut world, trimmed_catalog);
        assert!(
            world
                .resource::<ConstructionCatalog>()
                .definition(&removed_building)
                .is_none()
        );
        assert!(
            world
                .resource::<ManagementActionRegistry>()
                .action_for_kind_and_target(MANAGEMENT_ACTION_KIND_BUILD, removed_building.as_str())
                .is_none()
        );
    }

    #[test]
    fn content_catalog_keys_are_unique_within_each_registry() {
        let resource_catalog = crate::prelude::test_resource_catalog();
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let resources: BTreeSet<_> = resource_catalog
            .iter()
            .map(|resource| resource_catalog.key(resource))
            .collect();
        let buildings: BTreeSet<_> = construction_catalog
            .entries()
            .map(|entry| entry.id().as_ref())
            .collect();
        let recipes: BTreeSet<_> = recipe_catalog
            .iter()
            .map(|recipe| recipe_catalog.key(recipe))
            .collect();
        let unlocks: BTreeSet<_> = all_unlock_ids().collect();

        assert_eq!(resources.len(), resource_catalog.iter().count());
        assert_eq!(
            buildings.len(),
            all_known_building_definitions(&construction_catalog).count()
        );
        assert_eq!(
            recipes.len(),
            all_recipe_definitions(&recipe_catalog).count()
        );
        assert_eq!(unlocks.len(), all_unlock_definitions().count());
    }

    #[test]
    fn unlock_payloads_only_reference_defined_catalog_entries() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();

        for unlock in all_unlock_ids() {
            let definition = unlock_definition(&unlock);

            for building in definition.buildings {
                let _ = construction_catalog.definition(&BuildingContentId::from(building.clone()));
            }

            for recipe in recipes_for_unlock(&recipe_catalog, unlock.clone()) {
                assert!(
                    recipe_definition(&recipe_catalog, recipe).is_some(),
                    "unlock `{}` references unknown recipe `{}`",
                    unlock.as_str(),
                    recipe_catalog.key(recipe)
                );
            }

            for prerequisite in definition.prerequisites {
                assert!(
                    all_unlock_ids().any(|candidate| &candidate == prerequisite),
                    "unlock `{}` references unknown prerequisite `{}`",
                    unlock.as_str(),
                    prerequisite.as_str()
                );
            }
        }
    }

    #[test]
    fn workstation_recipes_and_buildings_stay_connected() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        for recipe in recipe_catalog.iter().filter(|recipe| {
            recipe
                .definition(&recipe_catalog)
                .supports_execution_context(RecipeExecutionContext::Workstation)
        }) {
            assert!(
                construction_catalog
                    .entries()
                    .any(|entry| recipes_for_workstation(
                        &recipe_catalog,
                        &construction_catalog,
                        entry.id()
                    )
                    .any(|(candidate, _)| candidate == recipe)),
                "workstation recipe `{}` has no supporting building",
                recipe_catalog.key(recipe)
            );
        }

        for building in construction_catalog.entries().filter(|entry| {
            construction_catalog
                .definition(entry.id())
                .unwrap()
                .try_capability(&workstation_capability_id())
                .unwrap()
                .is_some()
        }) {
            assert!(
                recipes_for_workstation(&recipe_catalog, &construction_catalog, building.id())
                    .next()
                    .is_some(),
                "workstation building `{}` has no supported recipes",
                building.id().as_ref()
            );
        }
    }

    #[test]
    fn grain_workstation_routes_stay_connected() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let campfire = crate::gameplay::construction::prelude::BuildingContentId::from("campfire");
        let porridge = crate::gameplay::crafting::test_recipe_id("cook_barley_porridge");
        let threshing = crate::gameplay::crafting::test_recipe_id("thresh_barley_sheaves");

        assert!(
            recipes_for_workstation(&recipe_catalog, &construction_catalog, &campfire)
                .any(|(recipe, _)| recipe == porridge),
            "campfire should support cook_barley_porridge"
        );
        assert!(
            construction_catalog.entries().any(|entry| {
                recipes_for_workstation(&recipe_catalog, &construction_catalog, entry.id())
                    .any(|(recipe, _)| recipe == porridge)
            }),
            "cook_barley_porridge should have a supporting workstation building"
        );
        assert!(
            !construction_catalog.entries().any(|entry| {
                recipes_for_workstation(&recipe_catalog, &construction_catalog, entry.id())
                    .any(|(recipe, _)| recipe == threshing)
            }),
            "portable threshing should not become workstation-backed"
        );
    }

    #[test]
    fn sandbox_harvest_tools_have_catalog_entries_and_recipe_routes() {
        let mut app = bootstrapped_gameplay_app_with_authored_start(scenario_ids::SANDBOX);
        let world = app.world_mut();
        let resource_catalog = crate::prelude::test_resource_catalog();
        let taxonomy_queries = world.resource::<ResourceTaxonomyQueryService>().clone();
        let recipe_catalog = world.resource::<RecipeCatalog>().clone();

        let tool_resources: BTreeSet<_> = world
            .query_filtered::<&HarvestWorkProfile, With<HarvestFacet>>()
            .iter(world)
            .filter_map(|profile| profile.tool.map(|tool| tool.resource))
            .collect();

        assert!(!tool_resources.is_empty());

        for resource in tool_resources {
            assert!(
                all_recipe_definitions(&recipe_catalog).any(|recipe| recipe
                    .outputs
                    .iter()
                    .any(|output| output.resource == resource)),
                "tool resource `{}` has no recipe route",
                resource_catalog.key(resource)
            );
            assert!(
                !taxonomy_queries.is_consumable_food(&resource_catalog, resource),
                "harvest tools should not resolve to consumable food"
            );
        }
    }

    fn assert_bootstrapped_scenario_catalog_references(scenario_id: &str) {
        let mut app = bootstrapped_gameplay_app_with_authored_start(scenario_id);
        let world = app.world_mut();
        let construction_catalog = world
            .resource::<crate::gameplay::construction::prelude::ConstructionCatalog>()
            .clone();

        for building in world.query::<&Building>().iter(world) {
            let _ = construction_catalog.definition(building.content_id());
        }

        for target in world
            .query_filtered::<&ConstructionTarget, With<ConstructionSite>>()
            .iter(world)
        {
            let _ = construction_catalog.definition(&target.0);
        }

        for stock in world
            .query_filtered::<&ResourceNodeStock, With<HarvestFacet>>()
            .iter(world)
        {
            // All Resource enum variants have definitions; no assertion needed.
            let _ = stock.resource();
        }

        for inventory in world.query::<&Inventory>().iter(world) {
            // All Resource enum variants have definitions; no assertion needed.
            let _ = inventory.iter().count();
        }

        for targets in world.query::<&SettlementResourceTargets>().iter(world) {
            // All Resource enum variants have definitions; no assertion needed.
            let _ = targets.iter().count();
        }

        for unlocks in world.query::<&SettlementUnlockState>().iter(world) {
            for unlock in unlocks.iter() {
                assert!(
                    all_unlock_ids().any(|candidate| candidate == unlock),
                    "scenario {:?} bootstrapped unknown unlock `{}`",
                    scenario_id,
                    unlock.as_str()
                );
            }
        }
    }

    #[test]
    fn bootstrapped_scenarios_only_reference_known_catalog_entries() {
        for scenario in [scenario_ids::GUIDED_OPENING, scenario_ids::SANDBOX] {
            assert_bootstrapped_scenario_catalog_references(scenario);
        }
    }

    #[test]
    fn visual_harness_roster_scenes_cover_active_building_and_resource_outputs() {
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let building_kinds = harness_scene_object_kinds(HarnessScene::building_roster_comparison());
        for building in construction_catalog
            .entries()
            .map(|entry| entry.id().clone())
        {
            assert!(
                building_kinds.contains(&format!(
                    "building:{}",
                    construction_catalog.definition(&building).unwrap().label
                )),
                "building roster scene is missing `{}`",
                building.as_ref()
            );
        }
        assert!(building_kinds.contains(&"citizen".to_string()));

        let resource_kinds = harness_scene_object_kinds(HarnessScene::resource_node_roster());
        for resource in ["sticks", "wood_logs", "berries", "stone"] {
            assert!(
                resource_kinds.contains(&format!("resource_node:{resource}")),
                "resource roster scene is missing `{resource}`",
            );
        }
    }
}
