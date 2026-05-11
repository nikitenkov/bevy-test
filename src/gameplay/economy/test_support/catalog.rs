use crate::gameplay::catalog::{
    ResourcePresentationCatalog, install_gameplay_catalogs, test_gameplay_catalogs,
};
#[cfg(test)]
use crate::gameplay::catalog::{
    test_resource_taxonomy_query_service, vanilla_ids::resource_semantics,
};
use crate::gameplay::economy::catalog::assets::{
    AuthoredRenewalAsset, ForestLifecyclePolicyAsset, ForestWoodLifecycleMembershipAsset,
    ResourceSelectorAsset, ResourceUiPresentationAsset, SeasonalNodeProfileAsset,
    SeasonalRenewalModifierAsset, WholeNodeRespawnPolicyAsset,
};
pub use crate::gameplay::economy::catalog::assets::{
    NodeCatalogAsset, NodeDefinitionAsset, NodeFacetAsset, ResourceCatalogAsset,
    ResourceConsumptionProfileAsset, ResourceDefinitionAsset, ResourcePresentationAsset,
    ResourceSpoilageAsset,
};
use crate::gameplay::economy::catalog::identity::ResourceConsumptionProfile;
use crate::gameplay::economy::catalog::loading::{
    CatalogLoadError, NODE_CATALOG_ASSET_PATH, RESOURCE_CATALOG_ASSET_PATH, load_ron_from_assets,
};
use crate::gameplay::economy::nodes::HarvestAccessRequirement;
use crate::gameplay::economy::{
    EconomyTuning, HarvestAccessRuleRegistry, Inventory, NodeCatalog, ProductionSupportActivity,
    ReservationPurposeId, ResourceCatalog, ResourceConcept, ResourceFamily, ResourceId,
    ResourceNodeKind, ResourceNodePresentationFamily, ResourceNodeRole, ResourceUiPresentation,
    StorageAccess, StorageAccessPolicyRegistry, StorageAccessRoleId,
};
use crate::gameplay::world::{GameTime, GameTimeConfig, GameTimeDuration};
use crate::prelude::*;

pub fn ensure_test_gameplay_catalogs(world: &mut World) {
    install_gameplay_catalogs(world)
        .expect("tests should install gameplay catalogs through the shared bootstrap");
}

pub fn test_resource_catalog() -> ResourceCatalog {
    test_gameplay_catalogs().resource_catalog
}

pub fn test_node_catalog() -> NodeCatalog {
    test_gameplay_catalogs().node_catalog
}

pub fn authored_facet(
    definition: &crate::gameplay::economy::catalog::ResourceNodeDefinition,
    resource: ResourceId,
) -> crate::gameplay::economy::catalog::ResourceNodeFacetDefinition {
    definition
        .exact_facet_definition_for_resource(resource)
        .expect("authored resource node should declare the requested harvest facet")
}

#[cfg(test)]
pub fn test_economy_tuning() -> EconomyTuning {
    EconomyTuning::load_from_assets().expect("tests should load economy tuning from assets")
}

pub fn test_node_kind(id: &str) -> ResourceNodeKind {
    test_node_catalog()
        .resolve(id)
        .unwrap_or_else(|_| panic!("unknown test node kind id `{id}`"))
}

pub fn test_node_role(key: &str) -> ResourceNodeRole {
    test_node_catalog()
        .resolve_role(key)
        .unwrap_or_else(|_| panic!("unknown test node role `{key}`"))
}

pub fn test_node_presentation_family(key: &str) -> ResourceNodePresentationFamily {
    test_node_catalog()
        .resolve_presentation_family(key)
        .unwrap_or_else(|_| panic!("unknown test node presentation family `{key}`"))
}

pub fn test_id(id: &str) -> ResourceId {
    test_resource_catalog()
        .resolve(id)
        .unwrap_or_else(|_| panic!("unknown test resource id `{id}`"))
}

pub fn test_resource_concept(key: &str) -> ResourceConcept {
    ResourceConcept::from_authored_key(key)
}

pub fn test_support_activity(key: &str) -> ProductionSupportActivity {
    test_resource_catalog()
        .resolve_support_activity(key)
        .unwrap_or_else(|_| panic!("unknown test production support activity `{key}`"))
}

#[cfg(test)]
#[derive(Debug, Clone)]
pub struct FoodSecurityTestContext {
    catalogs: crate::gameplay::catalog::GameplayCatalogs,
}

#[cfg(test)]
impl FoodSecurityTestContext {
    pub fn from_authored_assets() -> Self {
        Self {
            catalogs: test_gameplay_catalogs(),
        }
    }

    pub fn install(&self, world: &mut World) -> ResourceCatalog {
        let resource_catalog = self.catalogs.resource_catalog.clone();
        world.insert_resource(resource_catalog.clone());
        world.insert_resource(self.catalogs.recipe_catalog.clone());
        world.insert_resource(self.catalogs.crop_catalog.clone());
        world.insert_resource(self.catalogs.economy_policy.clone());
        world.insert_resource(self.catalogs.construction_catalog.clone());
        world.insert_resource(test_resource_taxonomy_query_service());
        if !world.contains_resource::<GameTime>() {
            world.insert_resource(GameTime::new(
                1,
                crate::gameplay::world::Season::Spring,
                0,
                0,
            ));
        }
        if !world.contains_resource::<GameTimeConfig>() {
            world.insert_resource(GameTimeConfig::default());
        }
        resource_catalog
    }

    pub fn grant_unlock(&self, world: &mut World, settlement: Entity, unlock: impl Into<Unlock>) {
        let mut unlocks = world
            .get_mut::<SettlementUnlockState>(settlement)
            .expect("food-security test settlements should expose unlock state");
        assert!(apply_unlock(&mut unlocks, unlock.into()));
    }

    pub fn seed_ready_food(
        &self,
        world: &mut World,
        settlement: Entity,
        resource: ResourceId,
        amount: u32,
    ) {
        self.assert_ready_food(resource);
        self.seed_public_stock(world, settlement, resource, amount);
    }

    pub fn seed_stable_raw_food(
        &self,
        world: &mut World,
        settlement: Entity,
        resource: ResourceId,
        amount: u32,
    ) {
        self.assert_stable_raw_food(resource);
        self.seed_public_stock(world, settlement, resource, amount);
    }

    pub fn seed_emergency_food(
        &self,
        world: &mut World,
        settlement: Entity,
        resource: ResourceId,
        amount: u32,
    ) {
        self.assert_emergency_food(resource);
        self.seed_public_stock(world, settlement, resource, amount);
    }

    pub fn build_workstation(
        &self,
        world: &mut World,
        settlement: Entity,
        building: impl Into<crate::gameplay::construction::prelude::BuildingContentId>,
    ) {
        world.spawn((BuildingBundle::new(settlement, building.into()),));
    }

    pub fn protect_barley_seed_stock(
        &self,
        world: &mut World,
        settlement: Entity,
        amount: u32,
        origin: GridPosition,
        field_count: usize,
    ) {
        self.seed_stable_raw_food(world, settlement, test_id("barley_grain"), amount);
        let origin = origin.coords();
        for offset in 0..field_count {
            let footprint = crate::gameplay::farming::FieldFootprint::rectangle(GridRect::new(
                origin.x + ((offset as i32) * 3),
                origin.y,
                2,
                2,
            ));
            world.spawn((
                Name::new("Protected Seed Barley Field"),
                crate::gameplay::farming::CultivatedField,
                crate::gameplay::farming::FieldCrop(
                    crate::gameplay::farming::CropId::from_authored_key("barley"),
                ),
                footprint.clone(),
                crate::gameplay::farming::FieldCellStates::from_footprint(
                    &footprint,
                    crate::gameplay::world::Season::Spring,
                ),
                crate::gameplay::farming::FieldLifecycleStage::Prepared,
                crate::gameplay::farming::FieldSeasonalWorkState::new(
                    crate::gameplay::world::Season::Spring,
                ),
                crate::gameplay::farming::FieldHarvestState::default(),
                BelongsToSettlement(settlement),
            ));
        }
    }

    fn seed_public_stock(
        &self,
        world: &mut World,
        settlement: Entity,
        resource: ResourceId,
        amount: u32,
    ) {
        let current_time = world
            .get_resource::<GameTime>()
            .copied()
            .unwrap_or_default();
        let config = world
            .get_resource::<GameTimeConfig>()
            .copied()
            .unwrap_or_default();
        let mut inventory = Inventory::default();
        inventory.add_at_time(resource, amount, current_time, &config);
        world.spawn((
            BelongsToSettlement(settlement),
            inventory,
            StorageAccess::Public,
        ));
    }

    fn assert_ready_food(&self, resource: ResourceId) {
        let taxonomy = test_resource_taxonomy_query_service();
        assert!(taxonomy.is_directly_consumable_food(&self.catalogs.resource_catalog, resource));
        assert!(
            !self
                .catalogs
                .resource_catalog
                .has_semantic(resource, resource_semantics::LAST_RESORT_EDIBLE)
        );
    }

    fn assert_stable_raw_food(&self, resource: ResourceId) {
        let taxonomy = test_resource_taxonomy_query_service();
        assert!(taxonomy.has_convertible_food_potential(&self.catalogs.resource_catalog, resource));
        assert!(!taxonomy.is_directly_consumable_food(&self.catalogs.resource_catalog, resource));
    }

    fn assert_emergency_food(&self, resource: ResourceId) {
        assert!(
            self.catalogs
                .resource_catalog
                .has_semantic(resource, resource_semantics::LAST_RESORT_EDIBLE)
        );
    }
}

pub fn test_reservation_purpose(key: &str) -> ReservationPurposeId {
    test_gameplay_catalogs()
        .reservation_purpose_registry
        .resolve(key)
        .unwrap_or_else(|_| panic!("unknown test reservation purpose `{key}`"))
}

pub fn test_storage_access_policy() -> StorageAccessPolicyRegistry {
    test_gameplay_catalogs().storage_access_policy_registry
}

pub fn test_storage_access_role(key: &str) -> StorageAccessRoleId {
    test_storage_access_policy()
        .resolve(key)
        .unwrap_or_else(|_| panic!("unknown test storage access role `{key}`"))
}

pub fn test_harvest_access_requirement(key: &str) -> HarvestAccessRequirement {
    HarvestAccessRequirement::from_authored_key(key)
}

#[derive(Debug, Clone)]
pub struct EconomyTestContext {
    resource_catalog: ResourceCatalog,
    node_catalog: NodeCatalog,
    presentation_catalog: ResourcePresentationCatalog,
    tuning: EconomyTuning,
}

impl EconomyTestContext {
    pub fn from_authored_assets() -> Self {
        let catalogs = test_gameplay_catalogs();
        Self::from_catalogs(catalogs.resource_catalog, catalogs.node_catalog)
    }

    pub fn from_resource_catalog_asset(
        resource_catalog_asset: ResourceCatalogAsset,
    ) -> Result<Self, CatalogLoadError> {
        Self::from_catalog_assets(resource_catalog_asset, NodeCatalogAsset { nodes: vec![] })
    }

    pub fn from_catalog_assets(
        resource_catalog_asset: ResourceCatalogAsset,
        node_catalog_asset: NodeCatalogAsset,
    ) -> Result<Self, CatalogLoadError> {
        let (resource_catalog, node_catalog) =
            compile_custom_test_economy_catalogs(resource_catalog_asset, node_catalog_asset)?;
        Ok(Self::from_catalogs(resource_catalog, node_catalog))
    }

    pub fn from_catalogs(resource_catalog: ResourceCatalog, node_catalog: NodeCatalog) -> Self {
        Self {
            presentation_catalog: ResourcePresentationCatalog::from_resource_catalog(
                &resource_catalog,
            ),
            resource_catalog,
            node_catalog,
            tuning: test_economy_tuning(),
        }
    }

    pub fn install(&self, world: &mut World) {
        world.insert_resource(self.resource_catalog.clone());
        world.insert_resource(self.node_catalog.clone());
        world.insert_resource(self.presentation_catalog.clone());
    }

    pub fn resource_catalog(&self) -> &ResourceCatalog {
        &self.resource_catalog
    }

    pub fn node_catalog(&self) -> &NodeCatalog {
        &self.node_catalog
    }

    pub fn presentation_catalog(&self) -> &ResourcePresentationCatalog {
        &self.presentation_catalog
    }

    pub const fn tuning(&self) -> &EconomyTuning {
        &self.tuning
    }

    pub fn resource(&self, id: &str) -> ResourceId {
        self.resource_catalog
            .resolve(id)
            .unwrap_or_else(|_| panic!("unknown test resource id `{id}`"))
    }

    pub fn node_kind(&self, id: &str) -> ResourceNodeKind {
        self.node_catalog
            .resolve(id)
            .unwrap_or_else(|_| panic!("unknown test node kind id `{id}`"))
    }

    pub fn node_role(&self, key: &str) -> ResourceNodeRole {
        self.node_catalog
            .resolve_role(key)
            .unwrap_or_else(|_| panic!("unknown test node role `{key}`"))
    }

    pub fn node_presentation_family(&self, key: &str) -> ResourceNodePresentationFamily {
        self.node_catalog
            .resolve_presentation_family(key)
            .unwrap_or_else(|_| panic!("unknown test node presentation family `{key}`"))
    }

    pub fn resource_concept(&self, key: &str) -> ResourceConcept {
        ResourceConcept::from_authored_key(key)
    }

    pub fn support_activity(&self, key: &str) -> ProductionSupportActivity {
        self.resource_catalog
            .resolve_support_activity(key)
            .unwrap_or_else(|_| panic!("unknown test production support activity `{key}`"))
    }

    pub fn add_inventory_at_time<R>(
        &self,
        inventory: &mut Inventory,
        resource: R,
        amount: u32,
        current_time: GameTime,
        config: &GameTimeConfig,
    ) where
        R: Into<ResourceId>,
    {
        inventory.add(
            resource,
            amount,
            current_time,
            config,
            &self.resource_catalog,
            &self.tuning,
        );
    }
}

#[derive(Debug, Default)]
pub struct TestResourceCatalogAssetBuilder {
    resources: Vec<ResourceDefinitionAsset>,
}

impl TestResourceCatalogAssetBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_authored_assets() -> Result<Self, CatalogLoadError> {
        let asset = load_ron_from_assets::<ResourceCatalogAsset>(RESOURCE_CATALOG_ASSET_PATH)?;
        Ok(Self {
            resources: asset.resources,
        })
    }

    pub fn with_resource(mut self, resource: ResourceDefinitionAsset) -> Self {
        self.resources.push(resource);
        self
    }

    pub fn build(self) -> ResourceCatalogAsset {
        ResourceCatalogAsset {
            resources: self.resources,
        }
    }
}

#[derive(Debug, Default)]
pub struct TestNodeCatalogAssetBuilder {
    nodes: Vec<NodeDefinitionAsset>,
}

impl TestNodeCatalogAssetBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_authored_assets() -> Result<Self, CatalogLoadError> {
        let asset = load_ron_from_assets::<NodeCatalogAsset>(NODE_CATALOG_ASSET_PATH)?;
        Ok(Self { nodes: asset.nodes })
    }

    pub fn with_node(mut self, node: NodeDefinitionAsset) -> Self {
        self.nodes.push(node);
        self
    }

    pub fn build(self) -> NodeCatalogAsset {
        NodeCatalogAsset { nodes: self.nodes }
    }
}

pub trait ResourceDefinitionAssetTestExt {
    fn with_ui(self, ui: ResourceUiPresentation) -> Self;
    fn with_consumption(self, consumption: ResourceConsumptionProfile) -> Self;
    fn with_concepts(self, concepts: &[&str]) -> Self;
    fn with_semantics(self, semantics: &[&str]) -> Self;
    fn with_spoilage_hours(self, shelf_life_hours: u16) -> Self;
}

impl ResourceDefinitionAssetTestExt for ResourceDefinitionAsset {
    fn with_ui(mut self, ui: ResourceUiPresentation) -> Self {
        self.ui = ui.into();
        self
    }

    fn with_consumption(mut self, consumption: ResourceConsumptionProfile) -> Self {
        self.consumption = consumption.into();
        self
    }

    fn with_concepts(mut self, concepts: &[&str]) -> Self {
        self.concepts = concepts
            .iter()
            .map(|concept| (*concept).to_string())
            .collect();
        self
    }

    fn with_semantics(mut self, semantics: &[&str]) -> Self {
        self.semantics = semantics
            .iter()
            .map(|semantic| (*semantic).to_string())
            .collect();
        self
    }

    fn with_spoilage_hours(mut self, shelf_life_hours: u16) -> Self {
        self.spoilage = Some(ResourceSpoilageAsset { shelf_life_hours });
        self
    }
}

pub fn resource_asset(id: &str, label: &str, family: ResourceFamily) -> ResourceDefinitionAsset {
    ResourceDefinitionAsset {
        id: id.to_string(),
        label: label.to_string(),
        compact_label: None,
        summary_label: None,
        family,
        concepts: Vec::new(),
        semantics: Vec::new(),
        spoilage: None,
        consumption: ResourceConsumptionProfileAsset::default(),
        ui: ResourceUiPresentationAsset::default(),
        presentation: ResourcePresentationAsset::default(),
    }
}

pub fn fixed_resource_node_asset(
    id: &str,
    label: &str,
    presentation_family: &str,
    roles: &[&str],
    resource: &str,
) -> NodeDefinitionAsset {
    NodeDefinitionAsset {
        id: id.to_string(),
        label: label.to_string(),
        presentation_family: presentation_family.to_string(),
        roles: roles.iter().map(|role| (*role).to_string()).collect(),
        occupies_cell: false,
        whole_node_respawn: None,
        forest_lifecycle: None,
        forest_wood_lifecycle: None,
        facets: vec![NodeFacetAsset {
            resource: ResourceSelectorAsset::Exact(resource.to_string()),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            seasonality: None,
            annual_restock: None,
            harvest_work: None,
            drives_forest_lifecycle: false,
        }],
    }
}

pub fn any_resource_node_asset(
    id: &str,
    label: &str,
    presentation_family: &str,
    roles: &[&str],
) -> NodeDefinitionAsset {
    NodeDefinitionAsset {
        id: id.to_string(),
        label: label.to_string(),
        presentation_family: presentation_family.to_string(),
        roles: roles.iter().map(|role| (*role).to_string()).collect(),
        occupies_cell: false,
        whole_node_respawn: None,
        forest_lifecycle: None,
        forest_wood_lifecycle: None,
        facets: vec![NodeFacetAsset {
            resource: ResourceSelectorAsset::Any,
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            seasonality: None,
            annual_restock: None,
            harvest_work: None,
            drives_forest_lifecycle: false,
        }],
    }
}

pub fn compile_custom_test_economy_catalogs(
    resource_catalog_asset: ResourceCatalogAsset,
    node_catalog_asset: NodeCatalogAsset,
) -> Result<(ResourceCatalog, NodeCatalog), CatalogLoadError> {
    let resource_catalog = ResourceCatalog::from_asset(resource_catalog_asset)?;
    let node_catalog = NodeCatalog::from_asset(node_catalog_asset, &resource_catalog)?;
    Ok((resource_catalog, node_catalog))
}

pub fn install_custom_test_economy_catalogs(
    world: &mut World,
    resource_catalog_asset: ResourceCatalogAsset,
    node_catalog_asset: NodeCatalogAsset,
) -> Result<(), CatalogLoadError> {
    let (resource_catalog, node_catalog) =
        compile_custom_test_economy_catalogs(resource_catalog_asset, node_catalog_asset)?;
    let presentation_catalog =
        ResourcePresentationCatalog::from_resource_catalog(&resource_catalog);

    world.insert_resource(resource_catalog);
    world.insert_resource(node_catalog);
    world.insert_resource(presentation_catalog);
    world.insert_resource(HarvestAccessRuleRegistry::default());
    world.insert_resource(StorageAccessPolicyRegistry::vanilla());
    Ok(())
}

pub fn install_mixed_yield_forest_tree_test_catalog(world: &mut World) -> ResourceNodeKind {
    install_custom_test_economy_catalogs(
        world,
        ResourceCatalogAsset {
            resources: vec![
                resource_asset(
                    "apples",
                    "Apples",
                    ResourceFamily::from_authored_key("food"),
                ),
                resource_asset(
                    "sticks",
                    "Sticks",
                    ResourceFamily::from_authored_key("material"),
                ),
            ],
        },
        NodeCatalogAsset {
            nodes: vec![NodeDefinitionAsset {
                id: "mixed_yield_forest_tree".into(),
                label: "Mixed Yield Forest Tree".into(),
                presentation_family: "mixed_yield_forest_tree".into(),
                roles: vec!["forest_source".into()],
                occupies_cell: true,
                whole_node_respawn: Some(WholeNodeRespawnPolicyAsset {
                    respawn_delay: GameTimeDuration::from_hours(168),
                }),
                forest_lifecycle: Some(ForestLifecyclePolicyAsset {
                    stump_duration: GameTimeDuration::from_hours(84),
                    sapling_duration: GameTimeDuration::from_hours(84),
                }),
                forest_wood_lifecycle: Some(ForestWoodLifecycleMembershipAsset {
                    family_id: "mixed_test_forest".into(),
                    layer: "living_tree".into(),
                }),
                facets: vec![
                    NodeFacetAsset {
                        resource: ResourceSelectorAsset::Exact("apples".into()),
                        access: test_harvest_access_requirement("adjacent_walkable"),
                        renewal: Some(AuthoredRenewalAsset {
                            max_ready: 6,
                            regrow_amount: 2,
                            regrow_interval_hours: 48,
                        }),
                        seasonality: Some(SeasonalNodeProfileAsset {
                            spring: SeasonalRenewalModifierAsset {
                                ready_cap: 100,
                                regrow_units: 100,
                                regrow_delay: 120,
                            },
                            summer: SeasonalRenewalModifierAsset {
                                ready_cap: 125,
                                regrow_units: 100,
                                regrow_delay: 90,
                            },
                            autumn: SeasonalRenewalModifierAsset {
                                ready_cap: 100,
                                regrow_units: 100,
                                regrow_delay: 100,
                            },
                            winter: SeasonalRenewalModifierAsset {
                                ready_cap: 0,
                                regrow_units: 0,
                                regrow_delay: 100,
                            },
                        }),
                        annual_restock: None,
                        harvest_work: None,
                        drives_forest_lifecycle: false,
                    },
                    NodeFacetAsset {
                        resource: ResourceSelectorAsset::Exact("sticks".into()),
                        access: test_harvest_access_requirement("adjacent_walkable"),
                        renewal: Some(AuthoredRenewalAsset {
                            max_ready: 4,
                            regrow_amount: 1,
                            regrow_interval_hours: 96,
                        }),
                        seasonality: Some(SeasonalNodeProfileAsset {
                            spring: SeasonalRenewalModifierAsset {
                                ready_cap: 100,
                                regrow_units: 100,
                                regrow_delay: 100,
                            },
                            summer: SeasonalRenewalModifierAsset {
                                ready_cap: 100,
                                regrow_units: 100,
                                regrow_delay: 100,
                            },
                            autumn: SeasonalRenewalModifierAsset {
                                ready_cap: 100,
                                regrow_units: 100,
                                regrow_delay: 100,
                            },
                            winter: SeasonalRenewalModifierAsset {
                                ready_cap: 80,
                                regrow_units: 100,
                                regrow_delay: 150,
                            },
                        }),
                        annual_restock: None,
                        harvest_work: None,
                        drives_forest_lifecycle: true,
                    },
                ],
            }],
        },
    )
    .expect("custom mixed-yield forest tree catalog should install");

    world
        .resource::<NodeCatalog>()
        .resolve("mixed_yield_forest_tree")
        .expect("custom mixed-yield forest tree kind should resolve")
}

pub fn custom_fresh_harvest_resource_catalog(resource_id: &str, label: &str) -> ResourceCatalog {
    ResourceCatalog::from_asset(
        TestResourceCatalogAssetBuilder::new()
            .with_resource(
                resource_asset(
                    resource_id,
                    label,
                    ResourceFamily::from_authored_key("food"),
                )
                .with_concepts(&["fresh_harvest_food"])
                .with_semantics(&["fresh_edible", "renewable_food"])
                .with_spoilage_hours(120),
            )
            .build(),
    )
    .expect("custom test resource catalog should build")
}
