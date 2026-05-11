use super::assets::{
    ResourceCatalogAsset, ResourceDefinitionAsset, ResourceFamilyCatalogAsset,
    ResourceFamilyDefinitionAsset,
};
use super::identity::{
    ProductionSupportActivity, ResourceConcept, ResourceConsumptionProfile, ResourceDefinition,
    ResourceFamily, ResourceFamilyId, ResourceIconRef, ResourceId, ResourceProductionSupport,
    ResourceSemanticId,
};
use super::loading::{
    CatalogLoadError, RESOURCE_CATALOG_ASSET_PATH, RESOURCE_FAMILY_CATALOG_ASSET_PATH,
    load_ron_from_assets,
};
use super::pipeline::{
    CatalogCoreBuilder, GroupIndexKey, GroupedRegistry, StableIdCatalog, StableIdRegistry,
};
use super::taxonomy::validate_definition;
use super::validation::ResourceFamilyDefinition;
use crate::gameplay::world::GameTimeDuration;
use crate::prelude::*;

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct ResourceCatalog {
    registry: StableIdRegistry<ResourceId, ResourceDefinition>,
    family_registry: StableIdRegistry<ResourceFamilyId, ResourceFamilyDefinition>,
    concept_slot: GroupIndexKey<ResourceConcept>,
    support_activity_slot: GroupIndexKey<ProductionSupportActivity>,
    semantic_slot: GroupIndexKey<ResourceSemanticId>,
}

impl ResourceCatalog {
    fn semantic_group(&self) -> super::pipeline::StableIdGroupAccess<'_, Self, ResourceSemanticId> {
        StableIdCatalog::group_access(self, self.semantic_slot, "resource semantic")
    }

    fn concept_group(&self) -> super::pipeline::StableIdGroupAccess<'_, Self, ResourceConcept> {
        StableIdCatalog::group_access(self, self.concept_slot, "resource concept")
    }

    fn support_activity_group(
        &self,
    ) -> super::pipeline::StableIdGroupAccess<'_, Self, ProductionSupportActivity> {
        StableIdCatalog::group_access(self, self.support_activity_slot, "support activity")
    }

    pub fn load_from_assets() -> Result<Self, CatalogLoadError> {
        let resource_asset =
            load_ron_from_assets::<ResourceCatalogAsset>(RESOURCE_CATALOG_ASSET_PATH)?;
        let family_asset =
            load_ron_from_assets::<ResourceFamilyCatalogAsset>(RESOURCE_FAMILY_CATALOG_ASSET_PATH)?;
        Self::from_assets(resource_asset, family_asset)
    }

    pub fn family_definition(&self, family: ResourceFamilyId) -> Option<&ResourceFamilyDefinition> {
        self.family_registry.definition(family)
    }

    pub fn family_key(&self, family: ResourceFamilyId) -> Option<&str> {
        self.family_registry.key(family)
    }

    pub fn display_family(&self, family: ResourceFamilyId) -> String {
        self.family_definition(family)
            .map(|definition| definition.label().to_string())
            .unwrap_or_else(|| self.family_registry.display(family, "resource family"))
    }

    pub fn resolve_family(&self, key: &str) -> Result<ResourceFamilyId, String> {
        self.family_registry
            .resolve(key)
            .map_err(|_| format!("Unknown resource family: {key}"))
    }

    pub fn family_entries(
        &self,
    ) -> impl Iterator<Item = (ResourceFamilyId, &ResourceFamilyDefinition)> + '_ {
        self.family_registry.entries()
    }

    pub fn try_definition(&self, resource: ResourceId) -> Option<&ResourceDefinition> {
        StableIdCatalog::try_definition(self, resource)
    }

    pub fn try_key(&self, resource: ResourceId) -> Option<&str> {
        StableIdCatalog::try_key(self, resource)
    }

    pub fn try_label(&self, resource: ResourceId) -> Option<&str> {
        self.try_definition(resource)
            .map(|definition| definition.label.as_str())
    }

    pub fn try_compact_label(&self, resource: ResourceId) -> Option<&str> {
        self.try_definition(resource)
            .map(|definition| definition.compact_label())
    }

    pub fn try_summary_label(&self, resource: ResourceId) -> Option<&str> {
        self.try_definition(resource)
            .map(|definition| definition.summary_label())
    }

    pub fn try_icon(&self, resource: ResourceId) -> Option<&ResourceIconRef> {
        self.try_definition(resource)
            .and_then(|definition| definition.ui.icon.as_ref())
    }

    pub fn display_key(&self, resource: ResourceId) -> String {
        StableIdCatalog::display_key(self, resource)
    }

    pub fn display_label(&self, resource: ResourceId) -> String {
        self.try_label(resource)
            .map(str::to_string)
            .unwrap_or_else(|| self.display_key(resource))
    }

    pub fn definition<R>(&self, resource: R) -> &ResourceDefinition
    where
        R: Into<ResourceId>,
    {
        StableIdCatalog::definition(self, resource.into())
    }

    pub fn key<R>(&self, resource: R) -> &str
    where
        R: Into<ResourceId>,
    {
        StableIdCatalog::key(self, resource.into())
    }

    pub fn label<R>(&self, resource: R) -> &str
    where
        R: Into<ResourceId>,
    {
        &self.definition(resource).label
    }

    pub fn compact_label<R>(&self, resource: R) -> &str
    where
        R: Into<ResourceId>,
    {
        self.definition(resource).compact_label()
    }

    pub fn summary_label<R>(&self, resource: R) -> &str
    where
        R: Into<ResourceId>,
    {
        self.definition(resource).summary_label()
    }

    pub fn icon<R>(&self, resource: R) -> Option<&ResourceIconRef>
    where
        R: Into<ResourceId>,
    {
        self.definition(resource).ui.icon.as_ref()
    }

    pub fn family<R>(&self, resource: R) -> ResourceFamily
    where
        R: Into<ResourceId>,
    {
        self.definition(resource).family
    }

    pub fn initial_spoilage_duration<R>(&self, resource: R) -> Option<GameTimeDuration>
    where
        R: Into<ResourceId>,
    {
        self.definition(resource).initial_spoilage_duration()
    }

    pub fn consumption_profile<R>(&self, resource: R) -> Option<ResourceConsumptionProfile>
    where
        R: Into<ResourceId>,
    {
        self.definition(resource).consumption_profile()
    }

    pub fn food_meal_value<R>(&self, resource: R) -> Option<u16>
    where
        R: Into<ResourceId>,
    {
        self.consumption_profile(resource)
            .map(|profile| profile.meal_value)
    }

    pub fn food_meal_value_for_amount<R>(&self, resource: R, amount: u32) -> Option<u32>
    where
        R: Into<ResourceId>,
    {
        self.consumption_profile(resource)
            .map(|profile| profile.meal_value_for_amount(amount))
    }

    pub fn has_semantic<R>(&self, resource: R, semantic: ResourceSemanticId) -> bool
    where
        R: Into<ResourceId>,
    {
        self.semantic_group()
            .contains_member(semantic, resource.into())
    }

    pub fn resources_with_semantic(
        &self,
        semantic: ResourceSemanticId,
    ) -> impl Iterator<Item = ResourceId> + '_ {
        self.semantic_group().members(semantic)
    }

    pub fn semantic_key(&self, semantic: ResourceSemanticId) -> Option<&str> {
        self.semantic_group().key(semantic)
    }

    pub fn display_semantic(&self, semantic: ResourceSemanticId) -> String {
        self.semantic_group().display(semantic)
    }

    pub fn resolve_semantic(&self, key: &str) -> Result<ResourceSemanticId, String> {
        self.semantic_group().resolve(key)
    }

    pub fn resolve(&self, id: &str) -> Result<ResourceId, String> {
        self.registry
            .resolve(id)
            .map_err(|_| format!("Unknown resource id: {id}"))
    }

    pub fn iter(&self) -> impl Iterator<Item = ResourceId> + '_ {
        StableIdCatalog::iter(self)
    }

    pub fn entries(&self) -> impl Iterator<Item = (ResourceId, &ResourceDefinition)> + '_ {
        StableIdCatalog::entries(self)
    }

    pub fn target_adjustment_step<R>(&self, resource: R) -> u32
    where
        R: Into<ResourceId>,
    {
        self.definition(resource)
            .ui
            .target
            .map_or(4, |target| target.adjustment_step)
    }

    pub fn tracked_target_roster(&self) -> impl Iterator<Item = (ResourceId, u32)> {
        let mut entries: Vec<(u16, ResourceId, u32)> = self
            .entries()
            .filter_map(|(id, def)| def.ui.target.map(|t| (t.order, id, t.default_amount)))
            .collect();
        entries.sort_by_key(|&(order, _, _)| order);
        entries.into_iter().map(|(_, id, default)| (id, default))
    }

    pub fn production_support<R>(&self, resource: R) -> Option<&ResourceProductionSupport>
    where
        R: Into<ResourceId>,
    {
        self.definition(resource).ui.production_support.as_ref()
    }

    pub fn resources_for_concept(
        &self,
        concept: ResourceConcept,
    ) -> impl Iterator<Item = ResourceId> + '_ {
        self.concept_group().members(concept)
    }

    pub fn concept_key(&self, concept: ResourceConcept) -> Option<&str> {
        self.concept_group().key(concept)
    }

    pub fn display_concept(&self, concept: ResourceConcept) -> String {
        self.concept_group().display(concept)
    }

    pub fn resolve_concept(&self, key: &str) -> Result<ResourceConcept, String> {
        self.concept_group().resolve(key)
    }

    pub fn unique_resource_for_concept(
        &self,
        concept: ResourceConcept,
    ) -> Result<Option<ResourceId>, String> {
        match self.concept_group().values(concept) {
            [] => Ok(None),
            [resource] => Ok(Some(*resource)),
            resources => Err(format!(
                "resource concept `{}` has {} providers; use resources_for_concept for multi-provider lookups",
                self.display_concept(concept),
                resources.len(),
            )),
        }
    }

    pub fn tools_for_activity(
        &self,
        activity: ProductionSupportActivity,
    ) -> impl Iterator<Item = ResourceId> + '_ {
        self.support_activity_group().members(activity)
    }

    pub fn unique_support_tool_for_activity(
        &self,
        activity: ProductionSupportActivity,
    ) -> Result<Option<ResourceId>, String> {
        match self.support_activity_group().values(activity) {
            [] => Ok(None),
            [resource] => Ok(Some(*resource)),
            resources => Err(format!(
                "production support activity `{}` has {} tool providers; use tools_for_activity for multi-provider lookups",
                self.display_support_activity(activity),
                resources.len(),
            )),
        }
    }

    pub fn support_activity_key(&self, activity: ProductionSupportActivity) -> Option<&str> {
        self.support_activity_group().key(activity)
    }

    pub fn display_support_activity(&self, activity: ProductionSupportActivity) -> String {
        self.support_activity_group().display(activity)
    }

    pub fn resolve_support_activity(&self, key: &str) -> Result<ProductionSupportActivity, String> {
        StableIdCatalog::resolve_group_key(
            self,
            self.support_activity_slot,
            key,
            "production support activity",
        )
    }

    #[cfg(test)]
    pub fn from_asset(asset: ResourceCatalogAsset) -> Result<Self, CatalogLoadError> {
        let family_asset =
            load_ron_from_assets::<ResourceFamilyCatalogAsset>(RESOURCE_FAMILY_CATALOG_ASSET_PATH)?;
        Self::from_assets(asset, family_asset)
    }

    pub fn from_assets(
        asset: ResourceCatalogAsset,
        family_asset: ResourceFamilyCatalogAsset,
    ) -> Result<Self, CatalogLoadError> {
        let family_registry = compile_family_registry(family_asset)?;
        let staged = StagedResources::from_authored(asset, &family_registry)?;
        let indexes = ResourceIndexes::build(&staged)?;
        Ok(Self::assemble(family_registry, indexes))
    }

    fn assemble(
        family_registry: StableIdRegistry<ResourceFamilyId, ResourceFamilyDefinition>,
        indexes: ResourceIndexes,
    ) -> Self {
        Self {
            registry: indexes.registry,
            family_registry,
            concept_slot: indexes.concept_slot,
            support_activity_slot: indexes.support_activity_slot,
            semantic_slot: indexes.semantic_slot,
        }
    }
}

impl StableIdCatalog for ResourceCatalog {
    type Id = ResourceId;
    type Definition = ResourceDefinition;

    fn registry(&self) -> &StableIdRegistry<Self::Id, Self::Definition> {
        &self.registry
    }

    fn missing_id_label(&self) -> &'static str {
        "resource"
    }

    fn active_catalog_label(&self) -> &'static str {
        "ResourceCatalog"
    }
}

#[derive(Debug)]
struct StagedResources {
    resources: Vec<StagedResource>,
}

impl StagedResources {
    fn from_authored(
        asset: ResourceCatalogAsset,
        family_registry: &StableIdRegistry<ResourceFamilyId, ResourceFamilyDefinition>,
    ) -> Result<Self, CatalogLoadError> {
        let mut staged = Self {
            resources: Vec::with_capacity(asset.resources.len()),
        };
        let mut seen_authored_ids = HashSet::with_capacity(asset.resources.len());
        let mut seen_runtime_ids = HashMap::with_capacity(asset.resources.len());

        for authored in asset.resources {
            let resource = ResourceId::from_authored_key(&authored.id);
            let key = prepare_resource_key(
                authored.id.clone(),
                resource,
                &mut seen_authored_ids,
                &mut seen_runtime_ids,
            )?;
            staged.resources.push(StagedResource::from_authored(
                key,
                authored,
                resource,
                family_registry,
            )?);
        }

        Ok(staged)
    }
}

#[derive(Debug, Clone)]
struct StagedResource {
    resource: ResourceId,
    key: String,
    definition: ResourceDefinition,
    concepts: Box<[(String, ResourceConcept)]>,
    semantics: Box<[(String, ResourceSemanticId)]>,
    support_activity: Option<StagedSupportActivity>,
}

impl StagedResource {
    fn from_authored(
        key: String,
        authored: ResourceDefinitionAsset,
        resource: ResourceId,
        family_registry: &StableIdRegistry<ResourceFamilyId, ResourceFamilyDefinition>,
    ) -> Result<Self, CatalogLoadError> {
        let concepts = authored
            .authored_concepts()
            .map(|(concept_key, concept)| (concept_key.to_string(), concept))
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let semantics = authored
            .authored_semantics()
            .map(|(semantic_key, semantic)| (semantic_key.to_string(), semantic))
            .collect::<Vec<_>>()
            .into_boxed_slice();

        if family_registry.definition(authored.family).is_none() {
            return Err(CatalogLoadError::InvalidDefinition {
                id: key.clone().into_boxed_str(),
                reason: format!("unknown resource family `{}`", authored.family.raw())
                    .into_boxed_str(),
            });
        }
        let definition =
            authored
                .into_definition()
                .map_err(|reason| CatalogLoadError::InvalidDefinition {
                    id: key.clone().into_boxed_str(),
                    reason: reason.into_boxed_str(),
                })?;
        validate_definition(&key, &definition)?;

        Ok(Self {
            resource,
            support_activity: staged_support_activity(&definition),
            key,
            definition,
            concepts,
            semantics,
        })
    }
}

#[derive(Debug, Clone)]
struct StagedSupportActivity {
    key: String,
    activity: ProductionSupportActivity,
}

#[derive(Debug)]
struct ResourceIndexes {
    registry: StableIdRegistry<ResourceId, ResourceDefinition>,
    concept_slot: GroupIndexKey<ResourceConcept>,
    support_activity_slot: GroupIndexKey<ProductionSupportActivity>,
    semantic_slot: GroupIndexKey<ResourceSemanticId>,
}

impl ResourceIndexes {
    fn build(staged: &StagedResources) -> Result<Self, CatalogLoadError> {
        let mut core = CatalogCoreBuilder::new(staged.resources.len());
        let concept_slot = core.register_group::<ResourceConcept>();
        let support_activity_slot = core.register_group::<ProductionSupportActivity>();
        let semantic_slot = core.register_group::<ResourceSemanticId>();

        for resource in &staged.resources {
            register_resource_concepts(
                &resource.key,
                resource.resource,
                &resource.concepts,
                core.group_mut(concept_slot),
            )?;
            register_resource_semantics(
                &resource.key,
                resource.resource,
                &resource.semantics,
                core.group_mut(semantic_slot),
            )?;
            register_support_activity(
                &resource.key,
                resource.resource,
                resource.support_activity.as_ref(),
                core.group_mut(support_activity_slot),
            )?;

            core.push(
                resource.resource,
                resource.key.clone(),
                resource.definition.clone(),
            );
        }

        Ok(Self {
            registry: core.finish(),
            concept_slot,
            support_activity_slot,
            semantic_slot,
        })
    }
}

fn compile_family_registry(
    asset: ResourceFamilyCatalogAsset,
) -> Result<StableIdRegistry<ResourceFamilyId, ResourceFamilyDefinition>, CatalogLoadError> {
    let mut core = CatalogCoreBuilder::new(asset.families.len());

    for authored in asset.families {
        register_family(&mut core, authored)?;
    }

    Ok(core.finish())
}

fn register_family(
    core: &mut CatalogCoreBuilder<ResourceFamilyId, ResourceFamilyDefinition>,
    authored: ResourceFamilyDefinitionAsset,
) -> Result<(), CatalogLoadError> {
    let ResourceFamilyDefinitionAsset {
        id,
        label,
        allowed_groups,
        allows_perishable_resources,
    } = authored;
    let family = ResourceFamilyId::from_authored_key(&id);
    let key = core.prepare_key(id.clone(), family, |authored_id, collides_with| {
        CatalogLoadError::InvalidDefinition {
            id: authored_id.clone().into_boxed_str(),
            reason: format!(
                "resource family id collision between `{authored_id}` and `{collides_with}`"
            )
            .into_boxed_str(),
        }
    })?;

    let mut allowed_group_ids = HashSet::new();
    for group_id in &allowed_groups {
        if !allowed_group_ids.insert(group_id.clone()) {
            return Err(CatalogLoadError::InvalidDefinition {
                id: key.clone().into_boxed_str(),
                reason: format!(
                    "resource family `{key}` lists taxonomy group `{group_id}` more than once"
                )
                .into_boxed_str(),
            });
        }
    }

    core.push(
        family,
        key,
        ResourceFamilyDefinitionAsset {
            id,
            label,
            allowed_groups,
            allows_perishable_resources,
        }
        .into_definition(),
    );
    Ok(())
}

fn prepare_resource_key(
    authored_id: String,
    resource: ResourceId,
    seen_authored_ids: &mut HashSet<String>,
    seen_runtime_ids: &mut HashMap<ResourceId, String>,
) -> Result<String, CatalogLoadError> {
    if !seen_authored_ids.insert(authored_id.clone()) {
        return Err(CatalogLoadError::DuplicateId {
            id: authored_id.into_boxed_str(),
        });
    }

    if let Some(collides_with) = seen_runtime_ids.insert(resource, authored_id.clone()) {
        return Err(CatalogLoadError::ResourceIdCollision {
            id: authored_id.into_boxed_str(),
            collides_with: collides_with.into_boxed_str(),
        });
    }

    Ok(authored_id)
}

fn register_resource_semantics(
    resource_key: &str,
    resource: ResourceId,
    semantics: &[(String, ResourceSemanticId)],
    semantic_index: &mut GroupedRegistry<ResourceSemanticId, ResourceId>,
) -> Result<(), CatalogLoadError> {
    for (semantic_key, semantic) in semantics {
        semantic_index.register(
            resource_key,
            semantic_key,
            *semantic,
            resource,
            "resource semantic",
        )?;
    }
    Ok(())
}

fn register_resource_concepts(
    resource_key: &str,
    resource: ResourceId,
    concepts: &[(String, ResourceConcept)],
    concept_index: &mut GroupedRegistry<ResourceConcept, ResourceId>,
) -> Result<(), CatalogLoadError> {
    let mut resource_concepts = HashSet::new();

    for (concept_key, concept) in concepts {
        if !resource_concepts.insert(*concept) {
            return Err(CatalogLoadError::InvalidDefinition {
                id: resource_key.into(),
                reason: format!("resource concept `{concept_key}` is listed more than once")
                    .into_boxed_str(),
            });
        }

        concept_index.register(
            resource_key,
            concept_key,
            *concept,
            resource,
            "resource concept",
        )?;
    }

    Ok(())
}

fn register_support_activity(
    resource_key: &str,
    resource: ResourceId,
    support_activity: Option<&StagedSupportActivity>,
    support_activity_index: &mut GroupedRegistry<ProductionSupportActivity, ResourceId>,
) -> Result<(), CatalogLoadError> {
    let Some(support_activity) = support_activity else {
        return Ok(());
    };
    support_activity_index.register(
        resource_key,
        &support_activity.key,
        support_activity.activity,
        resource,
        "production support activity",
    )?;
    Ok(())
}

fn staged_support_activity(definition: &ResourceDefinition) -> Option<StagedSupportActivity> {
    definition
        .ui
        .production_support
        .as_ref()
        .and_then(|support| support.posture.as_ref())
        .map(|posture| StagedSupportActivity {
            key: posture.activity_key.clone(),
            activity: posture.activity,
        })
}
