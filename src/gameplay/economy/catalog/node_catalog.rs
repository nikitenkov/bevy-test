use super::assets::NodeCatalogAsset;
use super::loading::{CatalogLoadError, NODE_CATALOG_ASSET_PATH, load_ron_from_assets};
use super::nodes::{
    ResourceNodeDefinition, ResourceNodeKind, ResourceNodePresentationFamily, ResourceNodeRole,
};
use super::pipeline::{
    CatalogCoreBuilder, GroupIndexKey, GroupedRegistry, StableIdCatalog, StableIdRegistry,
};
use super::resource_catalog::ResourceCatalog;
use crate::prelude::*;

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct NodeCatalog {
    registry: StableIdRegistry<ResourceNodeKind, ResourceNodeDefinition>,
    role_slot: GroupIndexKey<ResourceNodeRole>,
    presentation_family_slot: GroupIndexKey<ResourceNodePresentationFamily>,
}

impl NodeCatalog {
    fn role_group(&self) -> super::pipeline::StableIdGroupAccess<'_, Self, ResourceNodeRole> {
        StableIdCatalog::group_access(self, self.role_slot, "resource node role")
    }

    fn presentation_family_group(
        &self,
    ) -> super::pipeline::StableIdGroupAccess<'_, Self, ResourceNodePresentationFamily> {
        StableIdCatalog::group_access(
            self,
            self.presentation_family_slot,
            "resource node presentation family",
        )
    }

    pub fn load_from_assets(resource_catalog: &ResourceCatalog) -> Result<Self, CatalogLoadError> {
        let asset = load_ron_from_assets::<NodeCatalogAsset>(NODE_CATALOG_ASSET_PATH)?;
        Self::from_asset(asset, resource_catalog)
    }

    pub fn try_definition(&self, kind: ResourceNodeKind) -> Option<&ResourceNodeDefinition> {
        StableIdCatalog::try_definition(self, kind)
    }

    pub fn try_key(&self, kind: ResourceNodeKind) -> Option<&str> {
        StableIdCatalog::try_key(self, kind)
    }

    pub fn try_label(&self, kind: ResourceNodeKind) -> Option<&str> {
        self.try_definition(kind).map(ResourceNodeDefinition::label)
    }

    pub fn display_label(&self, kind: ResourceNodeKind) -> String {
        self.try_label(kind)
            .map(str::to_string)
            .unwrap_or_else(|| StableIdCatalog::display_key(self, kind))
    }

    pub fn definition(&self, kind: ResourceNodeKind) -> &ResourceNodeDefinition {
        StableIdCatalog::definition(self, kind)
    }

    pub fn key(&self, kind: ResourceNodeKind) -> &str {
        StableIdCatalog::key(self, kind)
    }

    pub fn nodes_with_role(
        &self,
        role: ResourceNodeRole,
    ) -> impl Iterator<Item = ResourceNodeKind> + '_ {
        self.role_group().members(role)
    }

    pub fn role_key(&self, role: ResourceNodeRole) -> Option<&str> {
        self.role_group().key(role)
    }

    pub fn display_role(&self, role: ResourceNodeRole) -> String {
        self.role_group().display(role)
    }

    pub fn resolve_role(&self, key: &str) -> Result<ResourceNodeRole, String> {
        self.role_group().resolve(key)
    }

    pub fn nodes_with_presentation_family(
        &self,
        family: ResourceNodePresentationFamily,
    ) -> impl Iterator<Item = ResourceNodeKind> + '_ {
        self.presentation_family_group().members(family)
    }

    pub fn presentation_family_key(&self, family: ResourceNodePresentationFamily) -> Option<&str> {
        self.presentation_family_group().key(family)
    }

    pub fn display_presentation_family(&self, family: ResourceNodePresentationFamily) -> String {
        self.presentation_family_group().display(family)
    }

    pub fn resolve_presentation_family(
        &self,
        key: &str,
    ) -> Result<ResourceNodePresentationFamily, String> {
        self.presentation_family_group().resolve(key)
    }

    pub fn resolve(&self, id: &str) -> Result<ResourceNodeKind, String> {
        self.registry
            .resolve(id)
            .map_err(|_| format!("Unknown resource node id: {id}"))
    }

    pub fn iter(&self) -> impl Iterator<Item = ResourceNodeKind> + '_ {
        StableIdCatalog::iter(self)
    }

    pub fn entries(
        &self,
    ) -> impl Iterator<Item = (ResourceNodeKind, &ResourceNodeDefinition)> + '_ {
        StableIdCatalog::entries(self)
    }

    pub fn from_asset(
        asset: NodeCatalogAsset,
        resource_catalog: &ResourceCatalog,
    ) -> Result<Self, CatalogLoadError> {
        let mut core = CatalogCoreBuilder::new(asset.nodes.len());
        let role_slot = core.register_group::<ResourceNodeRole>();
        let presentation_family_slot = core.register_group::<ResourceNodePresentationFamily>();

        for authored in asset.nodes {
            let kind = ResourceNodeKind::from_authored_key(&authored.id);
            let key = core.prepare_key(authored.id.clone(), kind, |id, collides_with| {
                CatalogLoadError::NodeIdCollision {
                    id: id.into_boxed_str(),
                    collides_with: collides_with.into_boxed_str(),
                }
            })?;

            register_node_roles(&key, &authored, kind, core.group_mut(role_slot))?;
            register_presentation_family(
                &key,
                &authored,
                kind,
                core.group_mut(presentation_family_slot),
            )?;

            let definition = authored
                .into_definition(kind, resource_catalog)
                .map_err(|e| CatalogLoadError::InvalidDefinition {
                    id: key.clone().into_boxed_str(),
                    reason: e.into_boxed_str(),
                })?;

            core.push(kind, key, definition);
        }

        let registry = core.finish();

        Ok(Self {
            registry,
            role_slot,
            presentation_family_slot,
        })
    }
}

impl StableIdCatalog for NodeCatalog {
    type Id = ResourceNodeKind;
    type Definition = ResourceNodeDefinition;

    fn registry(&self) -> &StableIdRegistry<Self::Id, Self::Definition> {
        &self.registry
    }

    fn missing_id_label(&self) -> &'static str {
        "resource node kind"
    }

    fn active_catalog_label(&self) -> &'static str {
        "NodeCatalog"
    }

    fn display_key_label(&self) -> &'static str {
        "resource node"
    }
}

fn register_node_roles(
    node_key: &str,
    authored: &super::assets::NodeDefinitionAsset,
    kind: ResourceNodeKind,
    role_index: &mut GroupedRegistry<ResourceNodeRole, ResourceNodeKind>,
) -> Result<(), CatalogLoadError> {
    for (role_key, role) in authored.authored_roles() {
        role_index.register(node_key, role_key, role, kind, "node role")?;
    }

    Ok(())
}

fn register_presentation_family(
    node_key: &str,
    authored: &super::assets::NodeDefinitionAsset,
    kind: ResourceNodeKind,
    presentation_family_index: &mut GroupedRegistry<
        ResourceNodePresentationFamily,
        ResourceNodeKind,
    >,
) -> Result<(), CatalogLoadError> {
    let family_key = authored.presentation_family.as_str();
    let family = ResourceNodePresentationFamily::from_authored_key(family_key);

    presentation_family_index.register(
        node_key,
        family_key,
        family,
        kind,
        "node presentation family",
    )?;
    Ok(())
}
