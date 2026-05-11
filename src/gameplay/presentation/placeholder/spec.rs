use std::borrow::Cow;

use super::assets::PlaceholderAssets;
use super::buildings;
use super::citizens;
use super::fields;
use super::resource_nodes::ResourceNodeVisualSummary;
use super::sites;
use super::starter_stash;
use super::walkers::WalkerVisualMotion;
use super::wildlife;
use crate::gameplay::ai::LifeState;
use crate::gameplay::catalog::ResourceNodePresentationRegistry;
use crate::gameplay::construction::prelude::{
    BuildingContentId, ConstructionCatalog, ConstructionTarget,
};
use crate::gameplay::economy::{NodeCatalog, ResourceCatalog};
use crate::gameplay::world::{
    ForestLifecycleStage, GridPosition, WildlifeSpeciesId, WildlifeSpeciesRegistry,
};
use crate::prelude::*;

#[derive(Clone)]
pub struct LandmarkVisualPieceSpec {
    pub label: Cow<'static, str>,
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
    pub transform: Transform,
}

impl LandmarkVisualPieceSpec {
    #[cfg(test)]
    pub fn resolved_transform(&self, root: Transform) -> Transform {
        root.mul_transform(self.transform)
    }
}

#[derive(Clone)]
pub struct PlaceholderVisualSpec {
    pub root_label: Cow<'static, str>,
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
    pub transform: Transform,
    pub pieces: Vec<LandmarkVisualPieceSpec>,
}

pub struct PlaceholderVisualKindResolver<'a> {
    pub construction_catalog: &'a ConstructionCatalog,
    pub resource_catalog: &'a ResourceCatalog,
    pub wildlife_registry: &'a WildlifeSpeciesRegistry,
}

pub struct PlaceholderVisualResolver<'a> {
    pub kind: PlaceholderVisualKindResolver<'a>,
    pub assets: &'a PlaceholderAssets,
    pub configs: &'a super::configs::PlaceholderConfigs,
    pub node_catalog: &'a NodeCatalog,
    pub presentation_registry: &'a ResourceNodePresentationRegistry,
}

impl<'a> PlaceholderVisualResolver<'a> {
    pub fn new(
        construction_catalog: &'a ConstructionCatalog,
        assets: &'a PlaceholderAssets,
        configs: &'a super::configs::PlaceholderConfigs,
        resource_catalog: &'a ResourceCatalog,
        node_catalog: &'a NodeCatalog,
        presentation_registry: &'a ResourceNodePresentationRegistry,
        wildlife_registry: &'a WildlifeSpeciesRegistry,
    ) -> Self {
        Self {
            kind: PlaceholderVisualKindResolver {
                construction_catalog,
                resource_catalog,
                wildlife_registry,
            },
            assets,
            configs,
            node_catalog,
            presentation_registry,
        }
    }
}

pub trait PlaceholderVisualRequest {
    fn kind_label(&self, resolver: &PlaceholderVisualKindResolver) -> String;
    fn resolve(&self, resolver: &PlaceholderVisualResolver) -> Option<PlaceholderVisualSpec>;
}

pub fn placeholder_visual_spec<Request: PlaceholderVisualRequest>(
    request: &Request,
    resolver: &PlaceholderVisualResolver,
) -> Option<PlaceholderVisualSpec> {
    request.resolve(resolver)
}

#[derive(Clone, Debug, PartialEq)]
pub struct StarterStashPlaceholderVisualRequest {
    pub position: GridPosition,
}

impl PlaceholderVisualRequest for StarterStashPlaceholderVisualRequest {
    fn kind_label(&self, _resolver: &PlaceholderVisualKindResolver) -> String {
        "starter_stash".to_string()
    }

    fn resolve(&self, resolver: &PlaceholderVisualResolver) -> Option<PlaceholderVisualSpec> {
        starter_stash::visual_spec(self.position, resolver.assets)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CitizenPlaceholderVisualRequest {
    pub world_position: Vec2,
    pub life_state: LifeState,
    pub pose_id: Option<super::configs::CitizenPoseId>,
    pub motion: citizens::CitizenVisualMotion,
}

impl PlaceholderVisualRequest for CitizenPlaceholderVisualRequest {
    fn kind_label(&self, _resolver: &PlaceholderVisualKindResolver) -> String {
        "citizen".to_string()
    }

    fn resolve(&self, resolver: &PlaceholderVisualResolver) -> Option<PlaceholderVisualSpec> {
        citizens::visual_spec(
            self.world_position,
            self.life_state,
            self.pose_id.as_ref(),
            self.motion,
            resolver.assets,
            resolver.configs,
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WildlifePlaceholderVisualRequest {
    pub world_position: Vec2,
    pub species: WildlifeSpeciesId,
    pub life_state: LifeState,
    pub maturity_stage: LivingMaturityStage,
    pub motion: WalkerVisualMotion,
}

impl PlaceholderVisualRequest for WildlifePlaceholderVisualRequest {
    fn kind_label(&self, resolver: &PlaceholderVisualKindResolver) -> String {
        resolver
            .wildlife_registry
            .visual_family(self.species)
            .to_string()
    }

    fn resolve(&self, resolver: &PlaceholderVisualResolver) -> Option<PlaceholderVisualSpec> {
        wildlife::visual_spec_with_maturity(
            self.world_position,
            self.species,
            self.life_state,
            self.maturity_stage,
            self.motion,
            resolver.kind.wildlife_registry,
            resolver.configs,
            resolver.assets,
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResourceNodePlaceholderVisualRequest {
    pub position: GridPosition,
    pub summary: ResourceNodeVisualSummary,
}

impl PlaceholderVisualRequest for ResourceNodePlaceholderVisualRequest {
    fn kind_label(&self, resolver: &PlaceholderVisualKindResolver) -> String {
        let kind = self
            .summary
            .resources()
            .into_iter()
            .map(|resource| resolver.resource_catalog.key(resource).to_string())
            .collect::<Vec<_>>()
            .join("+");
        match self.summary.forest_stage() {
            Some(ForestLifecycleStage::Stump) => format!("resource_node:{kind}@stump"),
            Some(ForestLifecycleStage::Sapling) => format!("resource_node:{kind}@sapling"),
            _ => format!("resource_node:{kind}"),
        }
    }

    fn resolve(&self, resolver: &PlaceholderVisualResolver) -> Option<PlaceholderVisualSpec> {
        super::resource_nodes::resource_node_placeholder_visual_spec(
            self.position,
            &self.summary,
            resolver.assets,
            resolver.configs,
            resolver.kind.resource_catalog,
            resolver.node_catalog,
            resolver.presentation_registry,
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuildingPlaceholderVisualRequest {
    pub content_id: BuildingContentId,
    pub position: GridPosition,
}

impl PlaceholderVisualRequest for BuildingPlaceholderVisualRequest {
    fn kind_label(&self, resolver: &PlaceholderVisualKindResolver) -> String {
        format!(
            "building:{}",
            resolver
                .construction_catalog
                .definition(&self.content_id)
                .map(|definition| definition.label.as_ref())
                .unwrap_or_else(|| self.content_id.as_str())
        )
    }

    fn resolve(&self, resolver: &PlaceholderVisualResolver) -> Option<PlaceholderVisualSpec> {
        super::structure_profiles::resolve_structure_placeholder_profile(
            resolver.kind.construction_catalog,
            &self.content_id,
        )
        .and_then(|profile| {
            buildings::visual_spec(
                &profile,
                resolver.kind.construction_catalog,
                &self.content_id,
                self.position,
                resolver.assets,
                resolver.configs,
            )
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConstructionSitePlaceholderVisualRequest {
    pub target: ConstructionTarget,
    pub position: GridPosition,
    pub blocked: bool,
}

impl PlaceholderVisualRequest for ConstructionSitePlaceholderVisualRequest {
    fn kind_label(&self, resolver: &PlaceholderVisualKindResolver) -> String {
        let label = resolver
            .construction_catalog
            .definition(&self.target.0)
            .map(|definition| definition.label.to_string())
            .unwrap_or_else(|| self.target.0.as_str().to_string());
        format!("construction_site:{label}")
    }

    fn resolve(&self, resolver: &PlaceholderVisualResolver) -> Option<PlaceholderVisualSpec> {
        super::structure_profiles::resolve_structure_placeholder_profile(
            resolver.kind.construction_catalog,
            &self.target.0,
        )
        .and_then(|profile| {
            sites::visual_spec(
                &profile,
                resolver.kind.construction_catalog,
                self.target.clone(),
                self.position,
                self.blocked,
                resolver.assets,
                resolver.configs,
            )
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SelectionMarkerPlaceholderVisualRequest {
    pub world_position: Vec2,
    pub radius: f32,
}

impl PlaceholderVisualRequest for SelectionMarkerPlaceholderVisualRequest {
    fn kind_label(&self, _resolver: &PlaceholderVisualKindResolver) -> String {
        "selection_marker".to_string()
    }

    fn resolve(&self, resolver: &PlaceholderVisualResolver) -> Option<PlaceholderVisualSpec> {
        Some(PlaceholderVisualSpec {
            root_label: "Selection Marker".into(),
            mesh: resolver.assets.disk_mesh.clone(),
            material: resolver.assets.selection_material.clone(),
            transform: Transform::from_translation(Vec3::new(
                self.world_position.x,
                0.04,
                self.world_position.y,
            ))
            .with_scale(Vec3::new(self.radius, 1.0, self.radius)),
            pieces: Vec::new(),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuildPreviewPlaceholderVisualRequest {
    pub content_id: BuildingContentId,
    pub anchor: GridPosition,
    pub valid: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CultivatedFieldPlaceholderVisualRequest {
    pub descriptor: fields::CultivatedFieldVisualDescriptor,
}

impl PlaceholderVisualRequest for CultivatedFieldPlaceholderVisualRequest {
    fn kind_label(&self, _resolver: &PlaceholderVisualKindResolver) -> String {
        let crop = self
            .descriptor
            .crop_presentation_id
            .as_deref()
            .unwrap_or("field");
        format!("cultivated_field:{crop}:{}", self.descriptor.stage.key())
    }

    fn resolve(&self, resolver: &PlaceholderVisualResolver) -> Option<PlaceholderVisualSpec> {
        fields::cultivated_field_placeholder_visual_spec(&self.descriptor, resolver.assets)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldDesignationPreviewPlaceholderVisualRequest {
    pub descriptor: fields::FieldDesignationPreviewVisualDescriptor,
}

impl PlaceholderVisualRequest for FieldDesignationPreviewPlaceholderVisualRequest {
    fn kind_label(&self, _resolver: &PlaceholderVisualKindResolver) -> String {
        format!(
            "field_designation_preview:{}",
            if self.descriptor.valid {
                "valid"
            } else {
                "invalid"
            }
        )
    }

    fn resolve(&self, resolver: &PlaceholderVisualResolver) -> Option<PlaceholderVisualSpec> {
        fields::field_designation_preview_placeholder_visual_spec(&self.descriptor, resolver.assets)
    }
}

impl PlaceholderVisualRequest for BuildPreviewPlaceholderVisualRequest {
    fn kind_label(&self, resolver: &PlaceholderVisualKindResolver) -> String {
        format!(
            "build_preview:{}:{}",
            resolver
                .construction_catalog
                .definition(&self.content_id)
                .map(|definition| definition.label.as_ref())
                .unwrap_or_else(|| self.content_id.as_str()),
            if self.valid { "valid" } else { "invalid" }
        )
    }

    fn resolve(&self, resolver: &PlaceholderVisualResolver) -> Option<PlaceholderVisualSpec> {
        let definition = resolver
            .kind
            .construction_catalog
            .definition(&self.content_id)?;
        let center = crate::gameplay::presentation::support::footprint_center(
            resolver.kind.construction_catalog,
            &self.content_id,
            self.anchor,
        );
        let material = if self.valid {
            resolver.assets.preview_valid_material.clone()
        } else {
            resolver.assets.preview_invalid_material.clone()
        };
        Some(PlaceholderVisualSpec {
            root_label: "Build Preview".into(),
            mesh: resolver.assets.cuboid_mesh.clone(),
            material,
            transform: Transform::from_translation(Vec3::new(center.x, 0.06, center.y)).with_scale(
                Vec3::new(
                    definition.footprint.x as f32,
                    0.12,
                    definition.footprint.y as f32,
                ),
            ),
            pieces: Vec::new(),
        })
    }
}
