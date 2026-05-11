use super::asset::{
    ResourceTaxonomyPolicyAsset, ResourceTaxonomyRequirementAsset,
    ResourceTaxonomySemanticGroupAsset,
};
use crate::gameplay::economy::catalog::identity::{
    ResourceDefinition, ResourceId, ResourceSemanticGroupId, ResourceSemanticId,
};
use crate::gameplay::economy::catalog::loading::CatalogLoadError;
use crate::gameplay::economy::catalog::pipeline::{CatalogCoreBuilder, StableIdRegistry};
use crate::gameplay::economy::catalog::resource_catalog::ResourceCatalog;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceTaxonomyPolicy {
    semantic_groups: StableIdRegistry<ResourceSemanticGroupId, ResourceTaxonomySemanticGroup>,
    required_group_relationships: Box<[ResourceTaxonomyGroupRequirement]>,
}

impl ResourceTaxonomyPolicy {
    pub fn new(
        semantic_groups: StableIdRegistry<ResourceSemanticGroupId, ResourceTaxonomySemanticGroup>,
        required_group_relationships: Vec<ResourceTaxonomyGroupRequirement>,
    ) -> Self {
        Self {
            semantic_groups,
            required_group_relationships: required_group_relationships.into_boxed_slice(),
        }
    }

    pub fn semantic_group(
        &self,
        group_id: ResourceSemanticGroupId,
    ) -> Option<&ResourceTaxonomySemanticGroup> {
        self.semantic_groups.definition(group_id)
    }

    pub fn display_semantic_group(&self, group_id: ResourceSemanticGroupId) -> String {
        self.semantic_groups
            .display(group_id, "resource taxonomy semantic group")
    }

    pub fn exclusive_groups(
        &self,
    ) -> impl Iterator<Item = (ResourceSemanticGroupId, &ResourceTaxonomySemanticGroup)> + '_ {
        self.semantic_groups
            .entries()
            .filter(|(_, group)| group.is_exclusive())
    }

    pub fn required_group_relationships(
        &self,
    ) -> impl Iterator<Item = &ResourceTaxonomyGroupRequirement> + '_ {
        self.required_group_relationships.iter()
    }

    pub fn group_matches_resource(
        &self,
        group_id: ResourceSemanticGroupId,
        resource_catalog: &ResourceCatalog,
        resource: ResourceId,
    ) -> bool {
        self.semantic_group(group_id).is_some_and(|group| {
            group.semantics().any(|semantic| {
                resource_catalog
                    .definition(resource)
                    .semantics
                    .contains(&semantic)
            })
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceTaxonomyFamilyRule {
    allowed_groups: Box<[String]>,
    allows_perishable_resources: bool,
}

impl ResourceTaxonomyFamilyRule {
    pub fn new(allowed_groups: Vec<String>, allows_perishable_resources: bool) -> Self {
        Self {
            allowed_groups: allowed_groups.into_boxed_slice(),
            allows_perishable_resources,
        }
    }

    pub fn allowed_groups(&self) -> impl Iterator<Item = &str> + '_ {
        self.allowed_groups.iter().map(String::as_str)
    }

    pub fn allows_perishable_resources(&self) -> bool {
        self.allows_perishable_resources
    }

    pub fn allows_resource(&self, definition: &ResourceDefinition) -> bool {
        self.allows_perishable_resources || !definition.is_perishable()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceTaxonomySemanticGroup {
    semantics: HashSet<ResourceSemanticId>,
    exclusive: bool,
}

impl ResourceTaxonomySemanticGroup {
    pub fn new(semantics: HashSet<ResourceSemanticId>) -> Self {
        Self {
            semantics,
            exclusive: false,
        }
    }

    pub fn is_exclusive(&self) -> bool {
        self.exclusive
    }

    pub fn semantics(&self) -> impl Iterator<Item = ResourceSemanticId> + '_ {
        self.semantics.iter().copied()
    }

    pub fn contains(&self, semantic: ResourceSemanticId) -> bool {
        self.semantics.contains(&semantic)
    }

    fn mark_exclusive(&mut self) {
        self.exclusive = true;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceTaxonomyGroupRequirement {
    when_group: ResourceSemanticGroupId,
    require_any_of_groups: Box<[ResourceSemanticGroupId]>,
}

impl ResourceTaxonomyGroupRequirement {
    pub fn new(
        when_group: ResourceSemanticGroupId,
        require_any_of_groups: Vec<ResourceSemanticGroupId>,
    ) -> Self {
        Self {
            when_group,
            require_any_of_groups: require_any_of_groups.into_boxed_slice(),
        }
    }

    pub fn when_group(&self) -> ResourceSemanticGroupId {
        self.when_group
    }

    pub fn require_any_of_groups(&self) -> impl Iterator<Item = ResourceSemanticGroupId> + '_ {
        self.require_any_of_groups.iter().copied()
    }
}

pub fn compile_policy(
    taxonomy_asset: &ResourceTaxonomyPolicyAsset,
) -> Result<ResourceTaxonomyPolicy, CatalogLoadError> {
    let mut semantic_groups = taxonomy_asset
        .semantic_groups
        .iter()
        .map(compile_semantic_group)
        .collect::<Result<Vec<_>, _>>()?;

    let mut semantic_group_ids = HashMap::new();
    for (index, (key, group_id, _)) in semantic_groups.iter().enumerate() {
        if let Some(existing_index) = semantic_group_ids.insert(*group_id, index) {
            let existing_key = &semantic_groups[existing_index].0;
            return Err(semantic_group_collision_error(key, existing_key));
        }
    }

    for group_key in &taxonomy_asset.exclusive_semantic_groups {
        let group_id = resolve_semantic_group_id(&semantic_groups, &semantic_group_ids, group_key)?;
        semantic_groups[*semantic_group_ids
            .get(&group_id)
            .expect("resolved semantic group ids should exist")]
        .2
        .mark_exclusive();
    }

    let required_group_relationships = taxonomy_asset
        .required_group_combinations
        .iter()
        .map(|asset| {
            compile_required_group_relationship(asset, &semantic_groups, &semantic_group_ids)
        })
        .collect::<Result<Vec<_>, _>>()?;

    let mut semantic_group_builder = CatalogCoreBuilder::new(semantic_groups.len());
    for (key, group_id, group) in semantic_groups {
        let prepared_key =
            semantic_group_builder.prepare_key(key, group_id, |id, collides_with| {
                semantic_group_collision_error(&id, &collides_with)
            })?;
        semantic_group_builder.push(group_id, prepared_key, group);
    }

    Ok(ResourceTaxonomyPolicy::new(
        semantic_group_builder.finish(),
        required_group_relationships,
    ))
}

fn compile_semantic_group(
    group: &ResourceTaxonomySemanticGroupAsset,
) -> Result<
    (
        String,
        ResourceSemanticGroupId,
        ResourceTaxonomySemanticGroup,
    ),
    CatalogLoadError,
> {
    let semantics = group
        .semantics
        .iter()
        .map(|semantic| ResourceSemanticId::from_authored_key(semantic))
        .collect::<HashSet<_>>();

    Ok((
        group.id.clone(),
        ResourceSemanticGroupId::from_authored_key(&group.id),
        ResourceTaxonomySemanticGroup::new(semantics),
    ))
}

fn compile_required_group_relationship(
    relationship: &ResourceTaxonomyRequirementAsset,
    semantic_groups: &[(
        String,
        ResourceSemanticGroupId,
        ResourceTaxonomySemanticGroup,
    )],
    semantic_group_ids: &HashMap<ResourceSemanticGroupId, usize>,
) -> Result<ResourceTaxonomyGroupRequirement, CatalogLoadError> {
    let when_group = resolve_semantic_group_id(
        semantic_groups,
        semantic_group_ids,
        relationship.when_group.as_ref(),
    )?;
    let require_any_of_groups = relationship
        .require_any_of_groups
        .iter()
        .map(|group_id| resolve_semantic_group_id(semantic_groups, semantic_group_ids, group_id))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ResourceTaxonomyGroupRequirement::new(
        when_group,
        require_any_of_groups,
    ))
}

fn resolve_semantic_group_id(
    semantic_groups: &[(
        String,
        ResourceSemanticGroupId,
        ResourceTaxonomySemanticGroup,
    )],
    semantic_group_ids: &HashMap<ResourceSemanticGroupId, usize>,
    group_key: &str,
) -> Result<ResourceSemanticGroupId, CatalogLoadError> {
    let group_id = ResourceSemanticGroupId::from_authored_key(group_key);
    let Some(group_index) = semantic_group_ids.get(&group_id).copied() else {
        return Err(CatalogLoadError::InvalidDefinition {
            id: group_key.into(),
            reason: "unknown taxonomy semantic group".into(),
        });
    };
    let existing_key = &semantic_groups[group_index].0;
    if existing_key != group_key {
        return Err(semantic_group_collision_error(group_key, existing_key));
    }
    Ok(group_id)
}

fn semantic_group_collision_error(group_key: &str, collides_with: &str) -> CatalogLoadError {
    CatalogLoadError::InvalidDefinition {
        id: group_key.into(),
        reason: format!("taxonomy semantic group id collides with authored id `{collides_with}`")
            .into_boxed_str(),
    }
}
