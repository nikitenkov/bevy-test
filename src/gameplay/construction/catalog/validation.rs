use super::super::authored_validation::AuthoredField;
use super::super::runtime::{AuthoredCapabilityParseContext, BuildingCapabilityRegistry};
use super::asset::{AuthoredConstructionDefinitionAsset, ConstructionCatalogLoadError};
use super::runtime::{
    BuildingCapabilities, BuildingDefinition, BuildingSemantics, ConstructionDefinition,
    MaterialCost,
};
use crate::prelude::*;

pub fn build_authored_building_definition(
    authored: &AuthoredConstructionDefinitionAsset,
    resource_catalog: &ResourceCatalog,
    recipe_catalog: &RecipeCatalog,
    capability_registry: &BuildingCapabilityRegistry,
) -> Result<BuildingDefinition, ConstructionCatalogLoadError> {
    let root = AuthoredField::root(&authored.id);
    Ok(BuildingDefinition {
        label: root.child("label").non_empty_text(&authored.label)?,
        compact_label: root
            .child("compact_label")
            .non_empty_text(&authored.compact_label)?,
        footprint: root
            .child("footprint")
            .validate_footprint(authored.footprint.into())?,
        visual_scale: root
            .child("visual_scale")
            .validate_visual_scale(authored.visual_scale.into())?,
        max_health: root
            .child("max_health")
            .nonzero_value(authored.max_health)?,
        construction: authored_construction_definition(authored, resource_catalog)?,
        unlock: authored_unlock(authored)?,
        semantics: authored_building_semantics(authored)?,
        capabilities: authored_building_capabilities(
            authored,
            resource_catalog,
            recipe_catalog,
            capability_registry,
        )?,
    })
}

fn authored_building_capabilities(
    authored: &AuthoredConstructionDefinitionAsset,
    resource_catalog: &ResourceCatalog,
    recipe_catalog: &RecipeCatalog,
    capability_registry: &BuildingCapabilityRegistry,
) -> Result<BuildingCapabilities, ConstructionCatalogLoadError> {
    let root = AuthoredField::root(&authored.id);
    let context =
        AuthoredCapabilityParseContext::new(&authored.id, recipe_catalog, resource_catalog);
    let mut capabilities = Vec::with_capacity(authored.capabilities.len());

    for authored_capability in &authored.capabilities {
        capabilities
            .push(capability_registry.parse_authored_capability(&context, authored_capability)?);
    }

    BuildingCapabilities::try_new(capabilities)
        .map_err(|error| root.child("capabilities").fail(error.to_string()))
}

fn authored_construction_definition(
    authored: &AuthoredConstructionDefinitionAsset,
    resource_catalog: &ResourceCatalog,
) -> Result<ConstructionDefinition, ConstructionCatalogLoadError> {
    let root = AuthoredField::root(&authored.id);

    let material_costs = root
        .child("material_costs")
        .validate_unique_items(
            &authored.material_costs,
            |item_field, cost| {
                item_field
                    .child("resource")
                    .require_non_empty_text(&cost.resource)?;
                item_field.child("amount").require_nonzero(cost.amount)?;

                let resource = resource_catalog.resolve(&cost.resource).map_err(|error| {
                    item_field.child("resource").fail(format!(
                        "unknown material resource `{}`: {error}",
                        cost.resource
                    ))
                })?;

                Ok((
                    MaterialCost::new(resource, cost.amount),
                    cost.resource.clone(),
                ))
            },
            |(cost, _)| cost.resource,
            |(_, resource_str)| format!("duplicate material resource `{resource_str}`"),
        )?
        .into_iter()
        .map(|(cost, _)| cost)
        .collect::<Vec<_>>();

    Ok(ConstructionDefinition {
        required_work: root
            .child("construction")
            .child("required_work")
            .nonzero_value(authored.construction.required_work)?,
        active_builder_limit: root
            .child("construction")
            .child("active_builder_limit")
            .nonzero_value(authored.construction.active_builder_limit)?,
        work_fixed_steps_per_unit: root
            .child("construction")
            .child("work_fixed_steps_per_unit")
            .nonzero_value(authored.construction.work_fixed_steps_per_unit)?,
        material_costs: material_costs.into(),
    })
}

fn authored_unlock(
    authored: &AuthoredConstructionDefinitionAsset,
) -> Result<Option<Unlock>, ConstructionCatalogLoadError> {
    let root = AuthoredField::root(&authored.id);
    authored
        .unlock
        .as_deref()
        .map(|unlock| {
            default_unlock_catalog()
                .resolve(unlock)
                .map_err(|error| root.child("unlock").fail(error))
        })
        .transpose()
}

fn authored_building_semantics(
    authored: &AuthoredConstructionDefinitionAsset,
) -> Result<BuildingSemantics, ConstructionCatalogLoadError> {
    let root = AuthoredField::root(&authored.id);

    let landmark_roles = root
        .child("semantics")
        .child("landmark_roles")
        .validate_unique_items(
            &authored.semantics.landmark_roles,
            |item_field, landmark_role| {
                item_field.require_non_empty_text(landmark_role.as_str())?;
                Ok(landmark_role.clone())
            },
            |landmark_role| landmark_role.clone(),
            |landmark_role| format!("duplicate landmark role `{landmark_role}`"),
        )?;

    let placeholder_family = authored
        .semantics
        .placeholder_family
        .as_ref()
        .map(|placeholder_family| {
            root.child("semantics")
                .child("placeholder_family")
                .require_non_empty_text(placeholder_family.as_str())?;
            Ok(placeholder_family.clone())
        })
        .transpose()?;

    Ok(BuildingSemantics::new(landmark_roles, placeholder_family))
}
