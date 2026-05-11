use std::str::FromStr;

use serde::Deserialize;
use strum::EnumString;

use crate::gameplay::economy::catalog::loading::{
    CatalogLoadError, HARVEST_ACCESS_RULE_CATALOG_ASSET_PATH, load_ron_from_assets,
};
use crate::gameplay::economy::{
    HarvestAccessRequirementId, NodeCatalog, ResourceCatalog, ResourceSelector,
};
use crate::gameplay::world::{GridPosition, GridRect, NavigationGrid, ResourceNodeBlocker};
use crate::prelude::*;

static DEFAULT_HARVEST_ACCESS_RULE_ASSET: OnceLock<HarvestAccessRuleCatalogAsset> = OnceLock::new();

pub trait HarvestAccessRule: Send + Sync + 'static {
    fn label(&self) -> &str;
    fn unreachable_blocker(&self) -> ResourceNodeBlocker;
    fn can_reach(&self, navigation: &NavigationGrid, position: GridPosition) -> bool;
}

#[derive(Resource)]
pub struct HarvestAccessRuleRegistry {
    rules: HashMap<HarvestAccessRequirementId, Box<dyn HarvestAccessRule>>,
}

impl HarvestAccessRuleRegistry {
    pub fn load_from_assets() -> Result<Self, CatalogLoadError> {
        Self::from_asset(load_ron_from_assets::<HarvestAccessRuleCatalogAsset>(
            HARVEST_ACCESS_RULE_CATALOG_ASSET_PATH,
        )?)
    }

    fn from_asset(asset: HarvestAccessRuleCatalogAsset) -> Result<Self, CatalogLoadError> {
        let mut registry = Self {
            rules: HashMap::new(),
        };

        for authored_rule in asset.rules {
            let authored_id = authored_rule.authored_id().to_string();
            let RegisteredHarvestAccessRule { id, rule } = authored_rule.into_runtime()?;
            if registry.rules.contains_key(&id) {
                return Err(CatalogLoadError::DuplicateId {
                    id: authored_id.into_boxed_str(),
                });
            }
            registry.rules.insert(id, rule);
        }

        Ok(registry)
    }

    pub fn register<R>(&mut self, id: HarvestAccessRequirementId, rule: R)
    where
        R: HarvestAccessRule,
    {
        self.rules.insert(id, Box::new(rule));
    }

    pub fn contains(&self, id: HarvestAccessRequirementId) -> bool {
        self.rules.contains_key(&id)
    }

    pub fn can_reach(
        &self,
        id: HarvestAccessRequirementId,
        navigation: &NavigationGrid,
        position: GridPosition,
    ) -> bool {
        self.rule(id).can_reach(navigation, position)
    }

    pub fn unreachable_blocker(&self, id: HarvestAccessRequirementId) -> ResourceNodeBlocker {
        self.rule(id).unreachable_blocker()
    }

    pub fn label(&self, id: HarvestAccessRequirementId) -> &str {
        self.rule(id).label()
    }

    fn try_rule(&self, id: HarvestAccessRequirementId) -> Option<&dyn HarvestAccessRule> {
        self.rules.get(&id).map(Box::as_ref)
    }

    fn rule(&self, id: HarvestAccessRequirementId) -> &dyn HarvestAccessRule {
        self.try_rule(id)
            .unwrap_or_else(|| panic!("harvest access rules should be validated at bootstrap"))
    }
}

pub fn validate_harvest_access_requirements(
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
    registry: &HarvestAccessRuleRegistry,
) -> Result<(), CatalogLoadError> {
    for node_kind in node_catalog.iter() {
        let definition = node_catalog.definition(node_kind);
        for (facet_index, facet) in definition.facets().enumerate() {
            let access = facet.access();
            if registry.contains(access) {
                continue;
            }

            return Err(CatalogLoadError::InvalidDefinition {
                id: node_catalog.key(node_kind).to_string().into_boxed_str(),
                reason: format!(
                    "facet #{facet_index} ({}) references missing harvest access rule {}",
                    describe_facet_selector(resource_catalog, facet.resource()),
                    access.raw(),
                )
                .into_boxed_str(),
            });
        }
    }

    Ok(())
}

fn describe_facet_selector(
    resource_catalog: &ResourceCatalog,
    selector: ResourceSelector,
) -> String {
    match selector {
        ResourceSelector::Any => String::from("any resource"),
        ResourceSelector::Exact(resource) => resource_catalog
            .try_key(resource)
            .map(|key| format!("resource `{key}`"))
            .unwrap_or_else(|| format!("resource {}", resource.raw())),
    }
}

impl Default for HarvestAccessRuleRegistry {
    fn default() -> Self {
        Self::from_asset(default_harvest_access_rule_asset())
            .expect("default harvest access rules should load from authored assets")
    }
}

fn default_harvest_access_rule_asset() -> HarvestAccessRuleCatalogAsset {
    DEFAULT_HARVEST_ACCESS_RULE_ASSET
        .get_or_init(|| {
            load_ron_from_assets::<HarvestAccessRuleCatalogAsset>(
                HARVEST_ACCESS_RULE_CATALOG_ASSET_PATH,
            )
            .expect("default harvest access rule asset should load from authored assets")
        })
        .clone()
}

#[derive(Debug, Clone, Deserialize)]
struct HarvestAccessRuleCatalogAsset {
    rules: Vec<HarvestAccessRuleAsset>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "family", rename_all = "snake_case")]
enum HarvestAccessRuleAsset {
    Fringe {
        id: String,
        label: String,
        blocker_kind: FringeAccessBlockerKindAsset,
    },
}

impl HarvestAccessRuleAsset {
    fn authored_id(&self) -> &str {
        match self {
            Self::Fringe { id, .. } => id,
        }
    }

    fn into_runtime(self) -> Result<RegisteredHarvestAccessRule, CatalogLoadError> {
        match self {
            Self::Fringe {
                id,
                label,
                blocker_kind,
            } => {
                let blocker_kind = blocker_kind.into_runtime(&id)?;
                Ok(RegisteredHarvestAccessRule::new(
                    HarvestAccessRequirementId::from_authored_key(&id),
                    FringeAccessRule {
                        label: label.into_boxed_str(),
                        blocker_kind,
                    },
                ))
            }
        }
    }
}

struct RegisteredHarvestAccessRule {
    id: HarvestAccessRequirementId,
    rule: Box<dyn HarvestAccessRule>,
}

impl RegisteredHarvestAccessRule {
    fn new<R>(id: HarvestAccessRequirementId, rule: R) -> Self
    where
        R: HarvestAccessRule,
    {
        Self {
            id,
            rule: Box::new(rule),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, EnumString)]
#[strum(serialize_all = "snake_case")]
enum FringeAccessBlockerKindAsset {
    Walkable,
    Shoreline,
    #[strum(default)]
    Unknown(String),
}

impl FringeAccessBlockerKindAsset {
    fn into_runtime(self, authored_id: &str) -> Result<FringeAccessBlockerKind, CatalogLoadError> {
        match self {
            Self::Walkable => Ok(FringeAccessBlockerKind::Walkable),
            Self::Shoreline => Ok(FringeAccessBlockerKind::Shoreline),
            Self::Unknown(key) => Err(CatalogLoadError::InvalidDefinition {
                id: authored_id.to_string().into_boxed_str(),
                reason: format!("unknown blocker kind `{key}`").into_boxed_str(),
            }),
        }
    }
}

impl<'de> Deserialize<'de> for FringeAccessBlockerKindAsset {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let key = String::deserialize(deserializer)?;
        Ok(Self::from_str(&key).unwrap_or(Self::Unknown(key)))
    }
}

#[derive(Debug, Clone, Copy)]
enum FringeAccessBlockerKind {
    Walkable,
    Shoreline,
}

impl FringeAccessBlockerKind {
    fn unreachable_blocker(self) -> ResourceNodeBlocker {
        match self {
            Self::Walkable => ResourceNodeBlocker::NoReachableApproach,
            Self::Shoreline => ResourceNodeBlocker::NoReachableBank,
        }
    }
}

#[derive(Debug, Clone)]
struct FringeAccessRule {
    label: Box<str>,
    blocker_kind: FringeAccessBlockerKind,
}

impl HarvestAccessRule for FringeAccessRule {
    fn label(&self) -> &str {
        self.label.as_ref()
    }

    fn unreachable_blocker(&self) -> ResourceNodeBlocker {
        self.blocker_kind.unreachable_blocker()
    }

    fn can_reach(&self, navigation: &NavigationGrid, position: GridPosition) -> bool {
        has_interaction_fringe(navigation, position)
    }
}

fn has_interaction_fringe(navigation: &NavigationGrid, position: GridPosition) -> bool {
    let coords = position.coords();
    !navigation
        .interaction_fringe(GridRect::new(coords.x, coords.y, 1, 1))
        .is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::economy::ResourceFamily;
    use crate::gameplay::economy::catalog::assets::ResourceSelectorAsset;
    use crate::gameplay::economy::test_support::{
        TestNodeCatalogAssetBuilder, TestResourceCatalogAssetBuilder,
        compile_custom_test_economy_catalogs, fixed_resource_node_asset, resource_asset,
    };

    #[test]
    fn harvest_access_registry_rejects_unknown_blocker_kinds() {
        let result = HarvestAccessRuleRegistry::from_asset(HarvestAccessRuleCatalogAsset {
            rules: vec![HarvestAccessRuleAsset::Fringe {
                id: String::from("bog_bank"),
                label: String::from("Bog Bank"),
                blocker_kind: FringeAccessBlockerKindAsset::Unknown(String::from("bog")),
            }],
        });

        assert!(matches!(
            result,
            Err(CatalogLoadError::InvalidDefinition { id, reason })
                if id.as_ref() == "bog_bank" && reason.as_ref() == "unknown blocker kind `bog`"
        ));
    }

    #[test]
    fn harvest_access_registry_rejects_duplicate_rule_ids() {
        let result = HarvestAccessRuleRegistry::from_asset(HarvestAccessRuleCatalogAsset {
            rules: vec![
                HarvestAccessRuleAsset::Fringe {
                    id: String::from("adjacent_walkable"),
                    label: String::from("Adjacent Walkable"),
                    blocker_kind: FringeAccessBlockerKindAsset::Walkable,
                },
                HarvestAccessRuleAsset::Fringe {
                    id: String::from("adjacent_walkable"),
                    label: String::from("Duplicate"),
                    blocker_kind: FringeAccessBlockerKindAsset::Walkable,
                },
            ],
        });

        assert!(matches!(
            result,
            Err(CatalogLoadError::DuplicateId { id }) if id.as_ref() == "adjacent_walkable"
        ));
    }

    #[test]
    fn default_harvest_access_registry_loads_tagged_fringe_rules_from_assets() {
        let registry = HarvestAccessRuleRegistry::default();

        let adjacent_walkable = HarvestAccessRequirementId::from_authored_key("adjacent_walkable");
        let shoreline_bank = HarvestAccessRequirementId::from_authored_key("shoreline_bank");

        assert!(registry.contains(adjacent_walkable));
        assert!(registry.contains(shoreline_bank));
        assert_eq!(registry.label(adjacent_walkable), "Adjacent Walkable");
        assert_eq!(registry.label(shoreline_bank), "Shoreline Bank");
    }

    #[test]
    fn harvest_access_validation_rejects_missing_rules_referenced_by_node_facets() {
        let sticks = resource_asset(
            "sticks",
            "Sticks",
            ResourceFamily::from_authored_key("material"),
        );
        let mut node = fixed_resource_node_asset(
            "fallen_branch",
            "Fallen Branch",
            "fallen_branch",
            &["gatherable"],
            "sticks",
        );
        node.facets[0].resource = ResourceSelectorAsset::Exact(String::from("sticks"));
        node.facets[0].access = HarvestAccessRequirementId::from_authored_key("missing_rule");
        let (resource_catalog, node_catalog) = compile_custom_test_economy_catalogs(
            TestResourceCatalogAssetBuilder::new()
                .with_resource(sticks)
                .build(),
            TestNodeCatalogAssetBuilder::new().with_node(node).build(),
        )
        .expect("test node catalog should compile");

        let result = validate_harvest_access_requirements(
            &resource_catalog,
            &node_catalog,
            &HarvestAccessRuleRegistry::default(),
        );

        assert!(matches!(
            result,
            Err(CatalogLoadError::InvalidDefinition { id, reason })
                if id.as_ref() == "fallen_branch"
                    && reason.as_ref().contains("resource `sticks`")
                    && reason.as_ref().contains("missing harvest access rule")
        ));
    }
}
