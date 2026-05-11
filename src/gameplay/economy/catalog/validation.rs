use crate::gameplay::crafting::RecipeCatalog;

use super::loading::CatalogLoadError;
use super::resource_catalog::ResourceCatalog;
use super::taxonomy::ResourceTaxonomyFamilyRule;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceFamilyDefinition {
    label: String,
    taxonomy_rule: ResourceTaxonomyFamilyRule,
}

impl ResourceFamilyDefinition {
    pub fn new(label: String, taxonomy_rule: ResourceTaxonomyFamilyRule) -> Self {
        Self {
            label,
            taxonomy_rule,
        }
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn taxonomy_rule(&self) -> &ResourceTaxonomyFamilyRule {
        &self.taxonomy_rule
    }
}

pub fn validate_catalog_relationships(
    resource_catalog: &ResourceCatalog,
    recipe_catalog: &RecipeCatalog,
) -> Result<(), CatalogLoadError> {
    let last_resort_edible =
        crate::gameplay::economy::ResourceSemanticId::from_authored_key("last_resort_edible");
    let fresh_edible =
        crate::gameplay::economy::ResourceSemanticId::from_authored_key("fresh_edible");

    for (resource, definition) in resource_catalog.entries() {
        if let Some(support) = definition.ui.production_support.as_ref() {
            let recipe = support.resolve_recipe(recipe_catalog).map_err(|error| {
                CatalogLoadError::InvalidDefinition {
                    id: resource_catalog.key(resource).into(),
                    reason: format!(
                        "unknown production support recipe `{}`: {error}",
                        support.recipe_id
                    )
                    .into_boxed_str(),
                }
            })?;
            let outputs_resource = recipe
                .definition(recipe_catalog)
                .outputs
                .iter()
                .any(|output| output.resource == resource);
            if !outputs_resource {
                return Err(CatalogLoadError::InvalidDefinition {
                    id: resource_catalog.key(resource).into(),
                    reason: "production support recipe must output the same resource".into(),
                });
            }
        }
    }

    for recipe in recipe_catalog.iter() {
        let definition = recipe.definition(recipe_catalog);
        let consumes_last_resort_edible = definition
            .inputs
            .iter()
            .any(|input| resource_catalog.has_semantic(input.resource, last_resort_edible));
        let produces_fresh_edible = definition
            .outputs
            .iter()
            .any(|output| resource_catalog.has_semantic(output.resource, fresh_edible));

        if consumes_last_resort_edible && produces_fresh_edible {
            return Err(CatalogLoadError::InvalidDefinition {
                id: recipe_catalog.key(recipe).into(),
                reason: "fresh edible recipes must not consume last-resort edible inputs".into(),
            });
        }
    }

    Ok(())
}
