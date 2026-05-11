use super::policy::ResourceTaxonomyPolicy;
use crate::gameplay::economy::catalog::identity::{ResourceDefinition, ResourceSemanticGroupId};
use crate::gameplay::economy::catalog::loading::CatalogLoadError;
use crate::gameplay::economy::catalog::resource_catalog::ResourceCatalog;

pub fn validate_definition(
    id: &str,
    definition: &ResourceDefinition,
) -> Result<(), CatalogLoadError> {
    if definition
        .ui
        .target
        .is_some_and(|target| target.adjustment_step == 0)
    {
        return Err(CatalogLoadError::InvalidDefinition {
            id: id.into(),
            reason: "target adjustment step must be greater than zero".into(),
        });
    }

    if definition.is_perishable()
        && definition
            .initial_spoilage_duration()
            .is_some_and(|duration| duration.is_zero())
    {
        return Err(CatalogLoadError::InvalidDefinition {
            id: id.into(),
            reason: "perishable resources must use a positive spoilage shelf life".into(),
        });
    }

    Ok(())
}

pub fn validate_catalog(
    resource_catalog: &ResourceCatalog,
    taxonomy: &ResourceTaxonomyPolicy,
) -> Result<(), CatalogLoadError> {
    validate_resource_family_definitions(resource_catalog, taxonomy)?;
    validate_resource_taxonomy(resource_catalog, taxonomy)
}

fn validate_resource_taxonomy(
    resource_catalog: &ResourceCatalog,
    taxonomy: &ResourceTaxonomyPolicy,
) -> Result<(), CatalogLoadError> {
    for (resource, definition) in resource_catalog.entries() {
        let key = resource_catalog.key(resource);

        for (group_id, group) in taxonomy.exclusive_groups() {
            let matches = group
                .semantics()
                .filter(|semantic| resource_catalog.has_semantic(resource, *semantic))
                .count();
            if matches > 1 {
                return Err(CatalogLoadError::InvalidDefinition {
                    id: key.into(),
                    reason: format!(
                        "semantic group `{}` allows at most one tag per resource",
                        taxonomy.display_semantic_group(group_id)
                    )
                    .into_boxed_str(),
                });
            }
        }

        let family_definition = resource_catalog
            .family_definition(definition.family)
            .ok_or_else(|| CatalogLoadError::InvalidDefinition {
                id: key.into(),
                reason: format!(
                    "missing resource family definition for `{}`",
                    resource_catalog.display_family(definition.family),
                )
                .into_boxed_str(),
            })?;
        let family_rule = family_definition.taxonomy_rule();
        if !family_rule.allows_resource(definition) {
            return Err(CatalogLoadError::InvalidDefinition {
                id: key.into(),
                reason: format!(
                    "{} resources cannot spoil",
                    resource_catalog.display_family(definition.family),
                )
                .into_boxed_str(),
            });
        }
        for semantic in definition.semantics.iter().copied() {
            let allowed = family_rule.allowed_groups().any(|group_id| {
                taxonomy
                    .semantic_group(ResourceSemanticGroupId::from_authored_key(group_id))
                    .is_some_and(|group| group.contains(semantic))
            });
            if allowed {
                continue;
            }

            return Err(CatalogLoadError::InvalidDefinition {
                id: key.into(),
                reason: format!(
                    "{} resources cannot use semantic `{}`",
                    resource_catalog.display_family(definition.family),
                    resource_catalog.display_semantic(semantic),
                )
                .into_boxed_str(),
            });
        }

        for requirement in taxonomy.required_group_relationships() {
            if !taxonomy.group_matches_resource(
                requirement.when_group(),
                resource_catalog,
                resource,
            ) {
                continue;
            }
            if requirement.require_any_of_groups().any(|group_id| {
                taxonomy.group_matches_resource(group_id, resource_catalog, resource)
            }) {
                continue;
            }

            let required_groups = requirement
                .require_any_of_groups()
                .map(|group_id| taxonomy.display_semantic_group(group_id))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(CatalogLoadError::InvalidDefinition {
                id: key.into(),
                reason: format!(
                    "semantic group `{}` requires one of [{required_groups}]",
                    taxonomy.display_semantic_group(requirement.when_group()),
                )
                .into_boxed_str(),
            });
        }
    }

    Ok(())
}

fn validate_resource_family_definitions(
    resource_catalog: &ResourceCatalog,
    taxonomy: &ResourceTaxonomyPolicy,
) -> Result<(), CatalogLoadError> {
    for (family, definition) in resource_catalog.family_entries() {
        if let Some(unknown_group) = definition
            .taxonomy_rule()
            .allowed_groups()
            .find(|group_id| {
                taxonomy
                    .semantic_group(ResourceSemanticGroupId::from_authored_key(group_id))
                    .is_none()
            })
        {
            return Err(CatalogLoadError::InvalidDefinition {
                id: resource_catalog.display_family(family).into_boxed_str(),
                reason: format!("unknown taxonomy semantic group `{unknown_group}`")
                    .into_boxed_str(),
            });
        }
    }

    Ok(())
}
