use super::super::{HarnessCameraPreset, HarnessScene};
use crate::gameplay::ai::{LifeState, LivingMaturityStage};
use crate::gameplay::catalog::{
    ResourceNodePresentationRegistry, load_gameplay_catalogs_from_assets,
};
use crate::gameplay::construction::prelude::{BuildingContentId, ConstructionTarget};
use crate::gameplay::economy::{NodeCatalog, ResourceNodeKind, ResourceNodeStock};
use crate::gameplay::farming::FieldFootprint;
use crate::gameplay::presentation::placeholder::{
    BuildPreviewPlaceholderVisualRequest, BuildingPlaceholderVisualRequest,
    CitizenPlaceholderVisualRequest, CitizenPoseId, CitizenVisualMotion,
    ConstructionSitePlaceholderVisualRequest, CultivatedFieldCellVisualDescriptor,
    CultivatedFieldPlaceholderVisualRequest, CultivatedFieldVisualDescriptor,
    CultivatedFieldVisualStage, FieldDesignationPreviewPlaceholderVisualRequest,
    FieldDesignationPreviewVisualDescriptor, PlaceholderConfigs, PlaceholderVisualKindResolver,
    PlaceholderVisualRequest, PlaceholderVisualResolver, PlaceholderVisualSpec,
    ResourceNodePlaceholderVisualRequest, ResourceNodeVisualSummary,
    SelectionMarkerPlaceholderVisualRequest, StarterStashPlaceholderVisualRequest,
    WalkerVisualMotion, WildlifePlaceholderVisualRequest, placeholder_visual_spec,
};
use crate::gameplay::settlement::ResourceId;
use crate::gameplay::world::{
    ExplorationPresentationMode, ForestLifecycleStage, GridPosition, GridRect,
    TerrainSurfaceDescriptor, WildlifeSpeciesId, WildlifeSpeciesRegistry, WorldExplorationState,
};
use crate::prelude::*;

type HarnessObjectResolver =
    Arc<dyn Fn(&PlaceholderVisualResolver) -> Option<PlaceholderVisualSpec> + Send + Sync>;

#[derive(Clone)]
pub struct HarnessObjectSpec {
    pub label: String,
    pub kind: String,
    resolve: HarnessObjectResolver,
}

impl HarnessObjectSpec {
    pub fn resolve(&self, resolver: &PlaceholderVisualResolver) -> Option<PlaceholderVisualSpec> {
        (self.resolve)(resolver)
    }
}

#[derive(Clone)]
pub struct HarnessUiContractSpec {
    pub label: String,
    pub kind: String,
}

#[derive(Clone)]
pub struct HarnessGroundVisualSpec {
    pub surface: TerrainSurfaceDescriptor,
    pub exploration: WorldExplorationState,
    pub mode: ExplorationPresentationMode,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HarnessObjectPresentation {
    #[default]
    Visible,
    Hidden,
    Ghosted,
}

impl HarnessObjectPresentation {
    fn kind_suffix(self) -> Option<&'static str> {
        match self {
            Self::Visible => None,
            Self::Hidden => Some("hidden"),
            Self::Ghosted => Some("ghosted"),
        }
    }
}

pub struct HarnessSceneSpec {
    pub scene: HarnessScene,
    pub label: String,
    pub description: String,
    pub default_camera: HarnessCameraPreset,
    pub focus: Vec2,
    pub extent: f32,
    pub stage_size: f32,
    pub ground_visual: Option<HarnessGroundVisualSpec>,
    pub objects: Vec<HarnessObjectSpec>,
    pub ui_contracts: Vec<HarnessUiContractSpec>,
}

#[derive(Clone, Copy)]
pub struct SceneFrame {
    pub default_camera: HarnessCameraPreset,
    pub focus: Vec2,
    pub extent: f32,
    pub stage_size: f32,
}

pub const fn scene_frame(
    default_camera: HarnessCameraPreset,
    focus: Vec2,
    extent: f32,
    stage_size: f32,
) -> SceneFrame {
    SceneFrame {
        default_camera,
        focus,
        extent,
        stage_size,
    }
}

pub fn scene_spec(
    scene: HarnessScene,
    frame: SceneFrame,
    objects: Vec<HarnessObjectSpec>,
) -> Result<HarnessSceneSpec, String> {
    Ok(HarnessSceneSpec {
        scene,
        label: scene.try_label()?,
        description: scene.try_description()?,
        default_camera: frame.default_camera,
        focus: frame.focus,
        extent: frame.extent,
        stage_size: frame.stage_size,
        ground_visual: None,
        objects,
        ui_contracts: Vec::new(),
    })
}

pub fn scene_spec_with_ui(
    scene: HarnessScene,
    frame: SceneFrame,
    objects: Vec<HarnessObjectSpec>,
    ui_contracts: Vec<HarnessUiContractSpec>,
) -> Result<HarnessSceneSpec, String> {
    let mut spec = scene_spec(scene, frame, objects)?;
    spec.ui_contracts = ui_contracts;
    Ok(spec)
}

pub fn building_content_id(id: &str) -> BuildingContentId {
    BuildingContentId::from(id)
}

pub fn building_kind(id: &str) -> BuildingContentId {
    building_content_id(id)
}

pub fn building_kinds() -> Result<Vec<BuildingContentId>, String> {
    Ok(load_gameplay_catalogs_from_assets()
        .map_err(|error| {
            format!("failed to load gameplay catalogs for harness building roster: {error}")
        })?
        .construction_catalog
        .entries()
        .map(|entry| entry.id().clone())
        .collect())
}

pub fn ui_contract(label: impl Into<String>, kind: impl Into<String>) -> HarnessUiContractSpec {
    HarnessUiContractSpec {
        label: label.into(),
        kind: kind.into(),
    }
}

pub fn starter_stash_object(
    label: impl Into<String>,
    position: GridPosition,
) -> Result<HarnessObjectSpec, String> {
    harness_object(label, StarterStashPlaceholderVisualRequest { position })
}

pub fn citizen_object(
    label: impl Into<String>,
    world_position: Vec2,
    life_state: LifeState,
    pose_id: CitizenPoseId,
) -> Result<HarnessObjectSpec, String> {
    citizen_motion_object(
        label,
        world_position,
        life_state,
        Some(pose_id),
        CitizenVisualMotion::default(),
    )
}

pub fn citizen_motion_object(
    label: impl Into<String>,
    world_position: Vec2,
    life_state: LifeState,
    pose_id: Option<CitizenPoseId>,
    motion: CitizenVisualMotion,
) -> Result<HarnessObjectSpec, String> {
    harness_object(
        label,
        CitizenPlaceholderVisualRequest {
            world_position,
            life_state,
            pose_id,
            motion,
        },
    )
}

pub fn wildlife_motion_object(
    label: impl Into<String>,
    world_position: Vec2,
    species: WildlifeSpeciesId,
    life_state: LifeState,
    maturity_stage: LivingMaturityStage,
    motion: WalkerVisualMotion,
    presentation: HarnessObjectPresentation,
) -> Result<HarnessObjectSpec, String> {
    harness_object_with_presentation(
        label,
        WildlifePlaceholderVisualRequest {
            world_position,
            species,
            life_state,
            maturity_stage,
            motion,
        },
        presentation,
    )
}

pub fn resource_node_object(
    label: impl Into<String>,
    position: GridPosition,
    resource: ResourceId,
    remaining: u32,
) -> Result<HarnessObjectSpec, String> {
    resource_node_object_with_presentation(
        label,
        position,
        resource,
        remaining,
        HarnessObjectPresentation::Visible,
    )
}

pub fn resource_node_object_with_presentation(
    label: impl Into<String>,
    position: GridPosition,
    resource: ResourceId,
    remaining: u32,
    presentation: HarnessObjectPresentation,
) -> Result<HarnessObjectSpec, String> {
    let (kind, stock) = harness_resource_node(resource, remaining)?;
    harness_object_with_presentation(
        label,
        ResourceNodePlaceholderVisualRequest {
            position,
            summary: ResourceNodeVisualSummary::single(kind, stock),
        },
        presentation,
    )
}

pub fn authored_resource_node_object(
    label: impl Into<String>,
    position: GridPosition,
    kind: ResourceNodeKind,
    resource: ResourceId,
    remaining: u32,
    presentation: HarnessObjectPresentation,
) -> Result<HarnessObjectSpec, String> {
    harness_object_with_presentation(
        label,
        ResourceNodePlaceholderVisualRequest {
            position,
            summary: ResourceNodeVisualSummary::single(
                kind,
                ResourceNodeStock::new(resource, remaining),
            ),
        },
        presentation,
    )
}

pub fn authored_resource_node_stage_object(
    label: impl Into<String>,
    position: GridPosition,
    kind: ResourceNodeKind,
    resource: ResourceId,
    remaining: u32,
    forest_stage: ForestLifecycleStage,
    presentation: HarnessObjectPresentation,
) -> Result<HarnessObjectSpec, String> {
    harness_object_with_presentation(
        label,
        ResourceNodePlaceholderVisualRequest {
            position,
            summary: ResourceNodeVisualSummary::single(
                kind,
                ResourceNodeStock::new(resource, remaining),
            )
            .with_forest_stage(forest_stage),
        },
        presentation,
    )
}

pub fn building_object(
    label: impl Into<String>,
    kind: BuildingContentId,
    position: GridPosition,
) -> Result<HarnessObjectSpec, String> {
    harness_object(
        label,
        BuildingPlaceholderVisualRequest {
            content_id: kind,
            position,
        },
    )
}

pub fn default_building_object(
    label: impl Into<String>,
    kind: BuildingContentId,
) -> Result<HarnessObjectSpec, String> {
    building_object(label, kind.clone(), harness_building_anchor(kind))
}

pub fn construction_site_object(
    label: impl Into<String>,
    target: ConstructionTarget,
    position: GridPosition,
    blocked: bool,
) -> Result<HarnessObjectSpec, String> {
    harness_object(
        label,
        ConstructionSitePlaceholderVisualRequest {
            target,
            position,
            blocked,
        },
    )
}

pub fn default_construction_site_object(
    label: impl Into<String>,
    target: ConstructionTarget,
    blocked: bool,
) -> Result<HarnessObjectSpec, String> {
    construction_site_object(
        label,
        target.clone(),
        harness_construction_site_anchor(target),
        blocked,
    )
}

pub fn build_preview_object(
    label: impl Into<String>,
    kind: BuildingContentId,
    anchor: GridPosition,
    valid: bool,
) -> Result<HarnessObjectSpec, String> {
    harness_object(
        label,
        BuildPreviewPlaceholderVisualRequest {
            content_id: kind,
            anchor,
            valid,
        },
    )
}

pub fn cultivated_field_object(
    label: impl Into<String>,
    crop_id: &str,
    rect: GridRect,
    stage: CultivatedFieldVisualStage,
    cell_stages: Vec<CultivatedFieldCellVisualDescriptor>,
) -> Result<HarnessObjectSpec, String> {
    let catalogs = load_gameplay_catalogs_from_assets().map_err(|error| {
        format!("failed to load gameplay catalogs for harness field object: {error}")
    })?;
    let crop = catalogs
        .crop_catalog
        .resolve(crop_id)
        .map_err(|error| format!("missing harness crop `{crop_id}`: {error}"))?;
    let definition = catalogs.crop_catalog.definition(crop);
    harness_object(
        label,
        CultivatedFieldPlaceholderVisualRequest {
            descriptor: CultivatedFieldVisualDescriptor {
                footprint: FieldFootprint::rectangle(rect),
                stage,
                cell_stages,
                crop_label: Some(definition.field_label.to_string()),
                crop_presentation_id: definition.presentation_id.as_ref().map(ToString::to_string),
            },
        },
    )
}

pub fn field_designation_preview_object(
    label: impl Into<String>,
    rect: GridRect,
    valid: bool,
) -> Result<HarnessObjectSpec, String> {
    harness_object(
        label,
        FieldDesignationPreviewPlaceholderVisualRequest {
            descriptor: FieldDesignationPreviewVisualDescriptor { rect, valid },
        },
    )
}

pub fn selection_marker_object(
    label: impl Into<String>,
    world_position: Vec2,
    radius: f32,
) -> Result<HarnessObjectSpec, String> {
    harness_object(
        label,
        SelectionMarkerPlaceholderVisualRequest {
            world_position,
            radius,
        },
    )
}

pub fn building_selection_marker_object(
    label: impl Into<String>,
    kind: BuildingContentId,
    anchor: GridPosition,
) -> Result<HarnessObjectSpec, String> {
    let catalogs = load_gameplay_catalogs_from_assets().map_err(|error| {
        format!("failed to load gameplay catalogs for harness selection marker: {error}")
    })?;
    let footprint = catalogs
        .construction_catalog
        .definition(&kind)
        .ok_or_else(|| format!("missing construction catalog entry for `{kind}` while building harness selection marker"))?
        .footprint;
    let center = crate::gameplay::presentation::support::footprint_center(
        &catalogs.construction_catalog,
        &kind,
        anchor,
    );
    let radius = footprint.x.max(footprint.y) as f32 + 0.25;
    selection_marker_object(label, center, radius)
}

pub fn construction_site_selection_marker_object(
    label: impl Into<String>,
    target: ConstructionTarget,
    anchor: GridPosition,
) -> Result<HarnessObjectSpec, String> {
    let content_id = target.0.clone();
    let catalogs = load_gameplay_catalogs_from_assets().map_err(|error| {
        format!("failed to load gameplay catalogs for harness site selection marker: {error}")
    })?;
    let footprint = catalogs
        .construction_catalog
        .definition(&content_id)
        .ok_or_else(|| {
            format!(
                "missing construction catalog entry for `{content_id}` while building harness site selection marker"
            )
        })?
        .footprint;
    let center = crate::gameplay::presentation::support::footprint_center(
        &catalogs.construction_catalog,
        &content_id,
        anchor,
    );
    let radius = footprint.x.max(footprint.y) as f32 + 0.25;
    selection_marker_object(label, center, radius)
}

fn harness_object<Request: PlaceholderVisualRequest + Clone + Send + Sync + 'static>(
    label: impl Into<String>,
    request: Request,
) -> Result<HarnessObjectSpec, String> {
    harness_object_with_presentation(label, request, HarnessObjectPresentation::Visible)
}

fn harness_object_with_presentation<
    Request: PlaceholderVisualRequest + Clone + Send + Sync + 'static,
>(
    label: impl Into<String>,
    request: Request,
    presentation: HarnessObjectPresentation,
) -> Result<HarnessObjectSpec, String> {
    let kind = with_harness_kind_resolver(|resolver| request.kind_label(resolver))?;
    let kind = presentation
        .kind_suffix()
        .map_or(kind.clone(), |suffix| format!("{kind}:{suffix}"));
    Ok(HarnessObjectSpec {
        label: label.into(),
        kind,
        resolve: Arc::new(move |resolver| match presentation {
            HarnessObjectPresentation::Visible => placeholder_visual_spec(&request, resolver),
            HarnessObjectPresentation::Hidden => None,
            HarnessObjectPresentation::Ghosted => {
                let mut spec = placeholder_visual_spec(&request, resolver)?;
                apply_debug_ghost_material(&mut spec, resolver.assets.debug_ghost_material.clone());
                Some(spec)
            }
        }),
    })
}

fn apply_debug_ghost_material(
    spec: &mut PlaceholderVisualSpec,
    material: Handle<StandardMaterial>,
) {
    spec.material = material.clone();
    for piece in &mut spec.pieces {
        piece.material = material.clone();
    }
}

fn with_harness_kind_resolver<T>(
    resolve: impl FnOnce(&PlaceholderVisualKindResolver) -> T,
) -> Result<T, String> {
    let catalogs = load_gameplay_catalogs_from_assets().map_err(|error| {
        format!("failed to load gameplay catalogs for harness object resolution: {error}")
    })?;
    let wildlife_registry = WildlifeSpeciesRegistry::shared();
    let resolver = PlaceholderVisualKindResolver {
        construction_catalog: &catalogs.construction_catalog,
        resource_catalog: &catalogs.resource_catalog,
        wildlife_registry,
    };
    Ok(resolve(&resolver))
}

fn harness_resource_node(
    resource: ResourceId,
    remaining: u32,
) -> Result<(ResourceNodeKind, ResourceNodeStock), String> {
    let catalogs = load_gameplay_catalogs_from_assets().map_err(|error| {
        format!("failed to load gameplay catalogs for harness resource node: {error}")
    })?;
    let placeholder_configs = PlaceholderConfigs::load_from_assets(&catalogs.construction_catalog)
        .map_err(|error| {
            format!("failed to load placeholder configs for harness resource node: {error}")
        })?;
    let presentation_registry =
        ResourceNodePresentationRegistry::from_policy(&catalogs.economy_policy);

    if let Some(kind) = authored_harness_resource_node_kind(
        resource,
        &catalogs.node_catalog,
        &placeholder_configs,
        &presentation_registry,
    ) {
        return Ok((kind, ResourceNodeStock::new(resource, remaining)));
    }

    Ok((
        catalogs.node_catalog.resolve("loose_pile").map_err(|_| {
            "failed to resolve authored `loose_pile` node for harness resource fallback".to_string()
        })?,
        ResourceNodeStock::new(resource, remaining),
    ))
}

fn authored_harness_resource_node_kind(
    resource: ResourceId,
    node_catalog: &NodeCatalog,
    placeholder_configs: &PlaceholderConfigs,
    presentation_registry: &ResourceNodePresentationRegistry,
) -> Option<ResourceNodeKind> {
    node_catalog.entries().find_map(|(kind, definition)| {
        (definition.primary_fixed_resource() == Some(resource)
            && presentation_registry
                .placeholder_profile(definition.presentation_family())
                .is_some_and(|profile| {
                    !placeholder_configs
                        .resource_node_placeholder_profile_uses_loose_pile_visual(profile)
                }))
        .then_some(kind)
    })
}

fn harness_building_anchor(kind: BuildingContentId) -> GridPosition {
    if kind == building_kind("campfire") {
        GridPosition::new(0, 0)
    } else {
        GridPosition::new(-1, -1)
    }
}

fn harness_construction_site_anchor(target: ConstructionTarget) -> GridPosition {
    if target.0 == building_content_id("campfire") {
        GridPosition::new(0, 0)
    } else {
        GridPosition::new(-1, -1)
    }
}
