mod node_compile;
mod resource_compile;
mod resource_relationships;
mod taxonomy;

use super::assets::{NodeCatalogAsset, ResourceCatalogAsset};
use super::identity::{
    FoodPreferenceTier, ProductionSupportPosture, ResourceConsumptionProfile,
    ResourceProductionSupport,
};
use super::loading::{
    CatalogLoadError, NODE_CATALOG_ASSET_PATH, RESOURCE_CATALOG_ASSET_PATH, load_ron_from_assets,
};
use super::*;
use crate::gameplay::catalog::{
    ResourcePresentationCatalog,
    vanilla_ids::{loose_pile_visuals, node_kinds},
};
use crate::gameplay::economy::EconomyPlugin;
use crate::gameplay::economy::catalog::{ResourceNodeKind, ResourceSelector};
use crate::gameplay::economy::test_support::{
    ResourceDefinitionAssetTestExt, TestNodeCatalogAssetBuilder, TestResourceCatalogAssetBuilder,
    any_resource_node_asset, compile_custom_test_economy_catalogs, fixed_resource_node_asset,
    resource_asset, test_node_presentation_family, test_node_role, test_resource_catalog,
    test_resource_concept, test_support_activity,
};
use crate::prelude::*;

static CWD_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
