use crate::gameplay::economy::{ResourceCatalog, ResourceIconId, ResourceId};
use crate::gameplay::ui::prelude::*;

use super::super::validation::validation_error;
use super::asset::{
    ResourceIconDescriptorAsset, ResourceIconPlaceholderAsset, ResourceIconRegistryAsset,
    ResourceIconRegistryLoadError,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceIconCoverageEntry {
    pub resource: ResourceId,
    pub resource_key: Box<str>,
    pub label: Box<str>,
    pub coverage: ResourceIconCoverage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceIconCoverage {
    Bespoke {
        image_path: Box<str>,
    },
    Placeholder {
        image_path: Box<str>,
        profile: Box<str>,
    },
}

impl ResourceIconCoverage {
    pub fn image_path(&self) -> &str {
        match self {
            Self::Bespoke { image_path } => image_path.as_ref(),
            Self::Placeholder { image_path, .. } => image_path.as_ref(),
        }
    }

    pub fn placeholder_profile(&self) -> Option<&str> {
        match self {
            Self::Bespoke { .. } => None,
            Self::Placeholder { profile, .. } => Some(profile.as_ref()),
        }
    }

    pub fn is_placeholder(&self) -> bool {
        matches!(self, Self::Placeholder { .. })
    }
}

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct ResourceIconRegistry {
    placeholder: ResourceIconPlaceholder,
    descriptors: HashMap<ResourceIconId, ResourceIconDescriptor>,
    cached_bespoke_descriptors: HashMap<ResourceId, ResourceIconDescriptor>,
}

impl ResourceIconRegistry {
    pub fn placeholder(&self) -> &ResourceIconPlaceholder {
        &self.placeholder
    }

    pub fn descriptor(&self, icon: ResourceIconId) -> Option<&ResourceIconDescriptor> {
        self.descriptors.get(&icon)
    }

    pub fn resolve<'a>(
        &'a self,
        resource: ResourceId,
        resource_catalog: &'a ResourceCatalog,
    ) -> ResolvedResourceIcon<'a> {
        let explicit_icon = resource_catalog
            .icon(resource)
            .and_then(|icon| self.descriptor(icon.icon));

        if let Some(descriptor) = explicit_icon {
            return ResolvedResourceIcon::Bespoke(descriptor);
        }

        if let Some(descriptor) = self.cached_bespoke_descriptors.get(&resource) {
            return ResolvedResourceIcon::Bespoke(descriptor);
        }

        ResolvedResourceIcon::Placeholder(&self.placeholder)
    }

    pub fn validate_resource_icon_assignments(
        &self,
        path: &str,
        resource_catalog: &ResourceCatalog,
    ) -> Result<(), ResourceIconRegistryLoadError> {
        for (resource, definition) in resource_catalog.entries() {
            let Some(icon) = definition.ui.icon.as_ref() else {
                continue;
            };

            let is_explicitly_defined = self.descriptor(icon.icon).is_some();
            let is_conventionally_defined = self.cached_bespoke_descriptors.contains_key(&resource);

            if !is_explicitly_defined && !is_conventionally_defined {
                return Err(validation_error(
                    path,
                    format!(
                        "resource `{}` references unknown icon `{}`",
                        resource_catalog.key(resource),
                        icon.icon_key
                    ),
                ));
            }
        }

        Ok(())
    }

    pub fn surfaced_resource_coverage(
        &self,
        resource_catalog: &ResourceCatalog,
    ) -> Vec<ResourceIconCoverageEntry> {
        let mut entries = resource_catalog
            .entries()
            .map(|(resource, _)| {
                let resolved = self.resolve(resource, resource_catalog);
                let coverage = match resolved {
                    ResolvedResourceIcon::Bespoke(descriptor) => ResourceIconCoverage::Bespoke {
                        image_path: descriptor.image_path.clone(),
                    },
                    ResolvedResourceIcon::Placeholder(placeholder) => {
                        ResourceIconCoverage::Placeholder {
                            image_path: placeholder.image_path.clone(),
                            profile: placeholder.profile.clone(),
                        }
                    }
                };

                ResourceIconCoverageEntry {
                    resource,
                    resource_key: resource_catalog.key(resource).into(),
                    label: resource_catalog.label(resource).into(),
                    coverage,
                }
            })
            .collect::<Vec<_>>();
        entries.sort_by(|left, right| left.resource_key.cmp(&right.resource_key));
        entries
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceIconDescriptor {
    pub image_path: Box<str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceIconPlaceholder {
    pub image_path: Box<str>,
    pub profile: Box<str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceTextFallbackPolicy {
    SummaryLabel,
    CompactLabel,
    Label,
}

impl ResourceTextFallbackPolicy {
    pub fn text(self, resource: ResourceId, resource_catalog: &ResourceCatalog) -> &str {
        match self {
            Self::SummaryLabel => resource_catalog.summary_label(resource),
            Self::CompactLabel => resource_catalog.compact_label(resource),
            Self::Label => resource_catalog.label(resource),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedResourceIcon<'a> {
    Bespoke(&'a ResourceIconDescriptor),
    Placeholder(&'a ResourceIconPlaceholder),
}

impl<'a> ResolvedResourceIcon<'a> {
    pub fn image_path(self) -> &'a str {
        match self {
            Self::Bespoke(descriptor) => descriptor.image_path.as_ref(),
            Self::Placeholder(placeholder) => placeholder.image_path.as_ref(),
        }
    }

    pub fn placeholder_profile(self) -> Option<&'a str> {
        match self {
            Self::Bespoke(_) => None,
            Self::Placeholder(placeholder) => Some(placeholder.profile.as_ref()),
        }
    }

    pub fn is_placeholder(self) -> bool {
        matches!(self, Self::Placeholder(_))
    }
}

pub fn compile_resource_icon_registry(
    asset: ResourceIconRegistryAsset,
    path: &str,
    resource_catalog: &ResourceCatalog,
) -> Result<ResourceIconRegistry, ResourceIconRegistryLoadError> {
    let placeholder = compile_placeholder(asset.placeholder, path)?;
    let mut descriptors = HashMap::with_capacity(asset.icons.len());

    for descriptor in asset.icons {
        let (id, key, descriptor) = compile_descriptor(descriptor, path)?;
        if descriptors.insert(id, descriptor).is_some() {
            return Err(validation_error(
                path,
                format!("resource icon registry declares duplicate icon id `{key}`"),
            ));
        }
    }

    let cached_bespoke_descriptors = discover_conventional_icons(resource_catalog);

    Ok(ResourceIconRegistry {
        placeholder,
        descriptors,
        cached_bespoke_descriptors,
    })
}

fn discover_conventional_icons(
    resource_catalog: &ResourceCatalog,
) -> HashMap<ResourceId, ResourceIconDescriptor> {
    let mut automatic_descriptors = HashMap::new();
    let assets_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");

    for (resource, _definition) in resource_catalog.entries() {
        let resource_key = resource_catalog.key(resource);
        let conventional_path = format!("icons/resources/{resource_key}.png");
        let absolute_path = assets_dir.join(&conventional_path);

        if absolute_path.is_file() {
            automatic_descriptors.insert(
                resource,
                ResourceIconDescriptor {
                    image_path: conventional_path.into(),
                },
            );
        }
    }

    automatic_descriptors
}

fn compile_placeholder(
    placeholder: ResourceIconPlaceholderAsset,
    path: &str,
) -> Result<ResourceIconPlaceholder, ResourceIconRegistryLoadError> {
    let image_path = require_image_path(path, "placeholder image_path", &placeholder.image_path)?;
    let profile = placeholder.profile.trim();
    if profile.is_empty() {
        return Err(validation_error(
            path,
            "resource icon registry placeholder must declare a profile",
        ));
    }

    Ok(ResourceIconPlaceholder {
        image_path,
        profile: profile.into(),
    })
}

fn compile_descriptor(
    descriptor: ResourceIconDescriptorAsset,
    path: &str,
) -> Result<(ResourceIconId, String, ResourceIconDescriptor), ResourceIconRegistryLoadError> {
    let id = descriptor.id.trim();
    if id.is_empty() {
        return Err(validation_error(
            path,
            "resource icon registry contains an icon with an empty id",
        ));
    }

    let image_path = require_image_path(
        path,
        &format!("icon `{id}` image_path"),
        &descriptor.image_path,
    )?;
    Ok((
        ResourceIconId::from_authored_key(id),
        id.to_string(),
        ResourceIconDescriptor { image_path },
    ))
}

fn require_image_path(
    path: &str,
    label: &str,
    image_path: &str,
) -> Result<Box<str>, ResourceIconRegistryLoadError> {
    let trimmed = image_path.trim();
    if trimmed.is_empty() {
        return Err(validation_error(path, format!("{label} must not be empty")));
    }

    let resolved = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(trimmed);
    if !resolved.is_file() {
        return Err(validation_error(
            path,
            format!("{label} `{trimmed}` does not exist under assets/"),
        ));
    }

    Ok(trimmed.into())
}
