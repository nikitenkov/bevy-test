use serde::Deserialize;

use super::super::{HarnessCameraPreset, HarnessScene};
use super::shared::{
    HarnessGroundVisualSpec, HarnessObjectPresentation, HarnessObjectSpec, HarnessSceneSpec,
    authored_resource_node_object, authored_resource_node_stage_object, build_preview_object,
    building_kind, building_object, building_selection_marker_object, citizen_motion_object,
    construction_site_object, construction_site_selection_marker_object, cultivated_field_object,
    field_designation_preview_object, resource_node_object_with_presentation, scene_frame,
    scene_spec_with_ui, starter_stash_object, ui_contract, wildlife_motion_object,
};
use crate::gameplay::ai::{LifeState, LivingMaturityStage};
use crate::gameplay::catalog::load_gameplay_catalogs_from_assets;
use crate::gameplay::construction::prelude::ConstructionTarget;
use crate::gameplay::presentation::placeholder::{
    ActivityMotion, CitizenPoseId, CitizenVisualMotion, CultivatedFieldCellVisualDescriptor,
    CultivatedFieldVisualStage, LocomotionMotion, WalkerVisualMotion,
};
use crate::gameplay::settlement::ResourceId;
use crate::gameplay::world::{
    ExplorationPresentationMode, ForestLifecycleStage, GridPosition, MapDimensions,
    TerrainRegistry, TerrainSurfaceDescriptor, WildlifeSpeciesId, WorldExplorationState,
};
use crate::prelude::*;

static FIXED_SCENES: LazyLock<Result<Box<[FixedSceneDefinition]>, String>> =
    LazyLock::new(load_fixed_scene_definitions);

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct FixedSceneDefinition {
    pub id: Box<str>,
    pub label: Box<str>,
    pub description: Box<str>,
    camera: FixedSceneCameraPreset,
    focus: Vec2Manifest,
    extent: f32,
    stage_size: f32,
    #[serde(default)]
    ground: Option<FixedSceneGroundManifest>,
    objects: Vec<FixedSceneObjectManifest>,
    #[serde(default)]
    ui_contracts: Vec<FixedSceneUiContractManifest>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum FixedSceneCameraPreset {
    Gameplay,
    Product,
    Comparison,
    Turntable,
}

impl From<FixedSceneCameraPreset> for HarnessCameraPreset {
    fn from(value: FixedSceneCameraPreset) -> Self {
        match value {
            FixedSceneCameraPreset::Gameplay => Self::Gameplay,
            FixedSceneCameraPreset::Product => Self::Product,
            FixedSceneCameraPreset::Comparison => Self::Comparison,
            FixedSceneCameraPreset::Turntable => Self::Turntable,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
struct Vec2Manifest {
    x: f32,
    y: f32,
}

impl From<Vec2Manifest> for Vec2 {
    fn from(value: Vec2Manifest) -> Self {
        Vec2::new(value.x, value.y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
struct GridPositionManifest {
    x: i32,
    y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
struct GridRectManifest {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
struct GridDimensionsManifest {
    width: u32,
    height: u32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct FixedSceneGroundManifest {
    dimensions: GridDimensionsManifest,
    #[serde(default)]
    starter_clearing: Option<GridRectManifest>,
    #[serde(default)]
    terrain_features: Vec<FixedSceneTerrainFeatureManifest>,
    #[serde(default)]
    discovered_rects: Vec<GridRectManifest>,
    #[serde(default)]
    visible_rects: Vec<GridRectManifest>,
    #[serde(default)]
    presentation_mode: FixedSceneExplorationPresentationModeManifest,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct FixedSceneTerrainFeatureManifest {
    terrain_id: Box<str>,
    rect: GridRectManifest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
struct CultivatedFieldCellVisualManifest {
    position: GridPositionManifest,
    stage: CultivatedFieldVisualStageManifest,
}

impl GridRectManifest {
    fn grid_rect(self) -> crate::gameplay::world::GridRect {
        crate::gameplay::world::GridRect::new(self.x, self.y, self.width, self.height)
    }
}

impl GridDimensionsManifest {
    fn map_dimensions(self) -> MapDimensions {
        MapDimensions::new(self.width, self.height, 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum CultivatedFieldVisualStageManifest {
    Fallow,
    Plowed,
    Sown,
    Growing,
    Tended,
    ReadyToHarvest,
    Harvested,
}

impl From<CultivatedFieldVisualStageManifest> for CultivatedFieldVisualStage {
    fn from(value: CultivatedFieldVisualStageManifest) -> Self {
        match value {
            CultivatedFieldVisualStageManifest::Fallow => Self::Fallow,
            CultivatedFieldVisualStageManifest::Plowed => Self::Plowed,
            CultivatedFieldVisualStageManifest::Sown => Self::Sown,
            CultivatedFieldVisualStageManifest::Growing => Self::Growing,
            CultivatedFieldVisualStageManifest::Tended => Self::Tended,
            CultivatedFieldVisualStageManifest::ReadyToHarvest => Self::ReadyToHarvest,
            CultivatedFieldVisualStageManifest::Harvested => Self::Harvested,
        }
    }
}

impl GridPositionManifest {
    fn grid_position(self) -> GridPosition {
        GridPosition::new(self.x, self.y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum FixedSceneObjectPresentationManifest {
    #[default]
    Visible,
    Hidden,
    Ghosted,
}

impl From<FixedSceneObjectPresentationManifest> for HarnessObjectPresentation {
    fn from(value: FixedSceneObjectPresentationManifest) -> Self {
        match value {
            FixedSceneObjectPresentationManifest::Visible => Self::Visible,
            FixedSceneObjectPresentationManifest::Hidden => Self::Hidden,
            FixedSceneObjectPresentationManifest::Ghosted => Self::Ghosted,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum FixedSceneExplorationPresentationModeManifest {
    #[default]
    Normal,
    DebugFullVision,
}

impl From<FixedSceneExplorationPresentationModeManifest> for ExplorationPresentationMode {
    fn from(value: FixedSceneExplorationPresentationModeManifest) -> Self {
        match value {
            FixedSceneExplorationPresentationModeManifest::Normal => Self::Normal,
            FixedSceneExplorationPresentationModeManifest::DebugFullVision => Self::DebugFullVision,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum HarnessLifeStateManifest {
    Alive,
    Dead,
}

impl From<HarnessLifeStateManifest> for LifeState {
    fn from(value: HarnessLifeStateManifest) -> Self {
        match value {
            HarnessLifeStateManifest::Alive => Self::Alive,
            HarnessLifeStateManifest::Dead => Self::Dead,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum HarnessMaturityStageManifest {
    Juvenile,
    Adult,
}

impl From<HarnessMaturityStageManifest> for LivingMaturityStage {
    fn from(value: HarnessMaturityStageManifest) -> Self {
        match value {
            HarnessMaturityStageManifest::Juvenile => Self::Juvenile,
            HarnessMaturityStageManifest::Adult => Self::Adult,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ForestLifecycleStageManifest {
    Stump,
    Sapling,
}

impl From<ForestLifecycleStageManifest> for ForestLifecycleStage {
    fn from(value: ForestLifecycleStageManifest) -> Self {
        match value {
            ForestLifecycleStageManifest::Stump => Self::Stump,
            ForestLifecycleStageManifest::Sapling => Self::Sapling,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
struct LocomotionMotionManifest {
    #[serde(default)]
    root_yaw: f32,
    #[serde(default)]
    locomotion_blend: f32,
    #[serde(default)]
    gait_phase: f32,
}

impl From<LocomotionMotionManifest> for LocomotionMotion {
    fn from(value: LocomotionMotionManifest) -> Self {
        Self {
            root_yaw: value.root_yaw,
            locomotion_blend: value.locomotion_blend,
            gait_phase: value.gait_phase,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
struct ActivityMotionManifest {
    #[serde(default)]
    activity_phase: f32,
    #[serde(default)]
    carry_blend: f32,
    #[serde(default)]
    work_blend: f32,
}

impl From<ActivityMotionManifest> for ActivityMotion {
    fn from(value: ActivityMotionManifest) -> Self {
        Self {
            activity_phase: value.activity_phase,
            carry_blend: value.carry_blend,
            work_blend: value.work_blend,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
struct CitizenMotionManifest {
    #[serde(default)]
    locomotion: LocomotionMotionManifest,
    #[serde(default)]
    activity: ActivityMotionManifest,
}

impl From<CitizenMotionManifest> for CitizenVisualMotion {
    fn from(value: CitizenMotionManifest) -> Self {
        Self {
            locomotion: value.locomotion.into(),
            activity: value.activity.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
struct WalkerMotionManifest {
    #[serde(default)]
    root_yaw: f32,
    #[serde(default)]
    locomotion_blend: f32,
    #[serde(default)]
    gait_phase: f32,
}

impl From<WalkerMotionManifest> for WalkerVisualMotion {
    fn from(value: WalkerMotionManifest) -> Self {
        Self {
            root_yaw: value.root_yaw,
            locomotion_blend: value.locomotion_blend,
            gait_phase: value.gait_phase,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct FixedSceneUiContractManifest {
    label: Box<str>,
    kind: Box<str>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum FixedSceneObjectManifest {
    StarterStash {
        label: Box<str>,
        position: GridPositionManifest,
    },
    Building {
        label: Box<str>,
        building_id: Box<str>,
        position: GridPositionManifest,
    },
    ConstructionSite {
        label: Box<str>,
        building_id: Box<str>,
        position: GridPositionManifest,
        blocked: bool,
    },
    ResourceNode {
        label: Box<str>,
        resource_id: Box<str>,
        position: GridPositionManifest,
        remaining: u32,
        #[serde(default)]
        presentation: FixedSceneObjectPresentationManifest,
    },
    AuthoredResourceNode {
        label: Box<str>,
        node_kind_id: Box<str>,
        resource_id: Box<str>,
        position: GridPositionManifest,
        remaining: u32,
        forest_stage: Option<ForestLifecycleStageManifest>,
        #[serde(default)]
        presentation: FixedSceneObjectPresentationManifest,
    },
    Citizen {
        label: Box<str>,
        world_position: Vec2Manifest,
        life_state: HarnessLifeStateManifest,
        pose_id: Option<Box<str>>,
        #[serde(default)]
        motion: CitizenMotionManifest,
    },
    Wildlife {
        label: Box<str>,
        world_position: Vec2Manifest,
        species_id: Box<str>,
        life_state: HarnessLifeStateManifest,
        maturity_stage: Option<HarnessMaturityStageManifest>,
        #[serde(default)]
        motion: WalkerMotionManifest,
        #[serde(default)]
        presentation: FixedSceneObjectPresentationManifest,
    },
    BuildPreview {
        label: Box<str>,
        building_id: Box<str>,
        anchor: GridPositionManifest,
        valid: bool,
    },
    CultivatedField {
        label: Box<str>,
        crop_id: Box<str>,
        rect: GridRectManifest,
        stage: CultivatedFieldVisualStageManifest,
        #[serde(default)]
        cells: Vec<CultivatedFieldCellVisualManifest>,
    },
    FieldDesignationPreview {
        label: Box<str>,
        rect: GridRectManifest,
        valid: bool,
    },
    BuildingSelectionMarker {
        label: Box<str>,
        building_id: Box<str>,
        anchor: GridPositionManifest,
    },
    ConstructionSiteSelectionMarker {
        label: Box<str>,
        building_id: Box<str>,
        anchor: GridPositionManifest,
    },
    CatalogBuildingRoster {
        first_row_origin: GridPositionManifest,
        second_row_origin: GridPositionManifest,
        first_row_len: usize,
        column_spacing: i32,
    },
}

pub fn fixed_scene_definitions() -> Result<std::slice::Iter<'static, FixedSceneDefinition>, String>
{
    FIXED_SCENES
        .as_ref()
        .map(|scenes| scenes.iter())
        .map_err(Clone::clone)
}

pub fn fixed_scene_definition(id: &str) -> Result<Option<&'static FixedSceneDefinition>, String> {
    Ok(fixed_scene_definitions()?.find(|scene| scene.id.as_ref() == id))
}

pub fn fixed_scene_spec(scene: HarnessScene) -> Result<Option<HarnessSceneSpec>, String> {
    let Some(definition) = fixed_scene_definition(&scene.id())? else {
        return Ok(None);
    };
    let mut objects = Vec::new();
    for object in &definition.objects {
        objects.extend(object.resolve()?);
    }
    let ui_contracts = definition
        .ui_contracts
        .iter()
        .map(|contract| ui_contract(contract.label.as_ref(), contract.kind.as_ref()))
        .collect();

    let mut spec = scene_spec_with_ui(
        scene,
        scene_frame(
            definition.camera.into(),
            definition.focus.into(),
            definition.extent,
            definition.stage_size,
        ),
        objects,
        ui_contracts,
    )?;
    spec.ground_visual = definition
        .ground
        .as_ref()
        .map(|ground| ground.resolve())
        .transpose()?;
    Ok(Some(spec))
}

impl FixedSceneGroundManifest {
    fn resolve(&self) -> Result<HarnessGroundVisualSpec, String> {
        let terrain_registry = TerrainRegistry::shared();
        let surface = TerrainSurfaceDescriptor::from_authored_regions(
            self.dimensions.map_dimensions(),
            self.starter_clearing.map(GridRectManifest::grid_rect),
            &self
                .terrain_features
                .iter()
                .map(|feature| {
                    Ok((
                        terrain_registry.resolve(feature.terrain_id.as_ref())?,
                        feature.rect.grid_rect(),
                    ))
                })
                .collect::<Result<Vec<_>, String>>()?,
            terrain_registry,
        );
        let mut exploration = WorldExplorationState::default();
        exploration.initialize_map(surface.dimensions());
        for rect in &self.discovered_rects {
            for cell in rect.grid_rect().iter_cells() {
                exploration.set_cell_discovered(cell);
            }
        }
        for rect in &self.visible_rects {
            for cell in rect.grid_rect().iter_cells() {
                exploration.set_cell_visible(cell);
            }
        }

        Ok(HarnessGroundVisualSpec {
            surface,
            exploration,
            mode: self.presentation_mode.into(),
        })
    }
}

impl FixedSceneObjectManifest {
    fn resolve(&self) -> Result<Vec<HarnessObjectSpec>, String> {
        match self {
            Self::StarterStash { label, position } => Ok(vec![starter_stash_object(
                label.as_ref(),
                position.grid_position(),
            )?]),
            Self::Building {
                label,
                building_id,
                position,
            } => Ok(vec![building_object(
                label.as_ref(),
                building_kind(building_id),
                position.grid_position(),
            )?]),
            Self::ConstructionSite {
                label,
                building_id,
                position,
                blocked,
            } => Ok(vec![construction_site_object(
                label.as_ref(),
                ConstructionTarget(building_kind(building_id)),
                position.grid_position(),
                *blocked,
            )?]),
            Self::ResourceNode {
                label,
                resource_id,
                position,
                remaining,
                presentation,
            } => Ok(vec![resource_node_object_with_presentation(
                label.as_ref(),
                position.grid_position(),
                ResourceId::from_authored_key(resource_id),
                *remaining,
                (*presentation).into(),
            )?]),
            Self::AuthoredResourceNode {
                label,
                node_kind_id,
                resource_id,
                position,
                remaining,
                forest_stage,
                presentation,
            } => {
                let node_kind = load_gameplay_catalogs_from_assets()
                    .map_err(|error| {
                        format!(
                            "failed to load gameplay catalogs for fixed harness authored resource node: {error}"
                        )
                    })?
                    .node_catalog
                    .resolve(node_kind_id)
                    .map_err(|_| {
                        format!("missing harness node kind `{node_kind_id}` in fixed harness scene")
                    })?;
                let object = match forest_stage {
                    Some(stage) => authored_resource_node_stage_object(
                        label.as_ref(),
                        position.grid_position(),
                        node_kind,
                        ResourceId::from_authored_key(resource_id),
                        *remaining,
                        (*stage).into(),
                        (*presentation).into(),
                    )?,
                    None => authored_resource_node_object(
                        label.as_ref(),
                        position.grid_position(),
                        node_kind,
                        ResourceId::from_authored_key(resource_id),
                        *remaining,
                        (*presentation).into(),
                    )?,
                };
                Ok(vec![object])
            }
            Self::Citizen {
                label,
                world_position,
                life_state,
                pose_id,
                motion,
            } => Ok(vec![citizen_motion_object(
                label.as_ref(),
                (*world_position).into(),
                (*life_state).into(),
                pose_id
                    .as_ref()
                    .map(|pose| CitizenPoseId::from(pose.as_ref())),
                (*motion).into(),
            )?]),
            Self::Wildlife {
                label,
                world_position,
                species_id,
                life_state,
                maturity_stage,
                motion,
                presentation,
            } => Ok(vec![wildlife_motion_object(
                label.as_ref(),
                (*world_position).into(),
                WildlifeSpeciesId::from_authored_key(species_id),
                (*life_state).into(),
                maturity_stage
                    .map(Into::into)
                    .unwrap_or(LivingMaturityStage::Adult),
                (*motion).into(),
                (*presentation).into(),
            )?]),
            Self::BuildPreview {
                label,
                building_id,
                anchor,
                valid,
            } => Ok(vec![build_preview_object(
                label.as_ref(),
                building_kind(building_id),
                anchor.grid_position(),
                *valid,
            )?]),
            Self::CultivatedField {
                label,
                crop_id,
                rect,
                stage,
                cells,
            } => Ok(vec![cultivated_field_object(
                label.as_ref(),
                crop_id,
                rect.grid_rect(),
                (*stage).into(),
                cells
                    .iter()
                    .map(|cell| CultivatedFieldCellVisualDescriptor {
                        position: cell.position.grid_position(),
                        stage: cell.stage.into(),
                    })
                    .collect(),
            )?]),
            Self::FieldDesignationPreview { label, rect, valid } => {
                Ok(vec![field_designation_preview_object(
                    label.as_ref(),
                    rect.grid_rect(),
                    *valid,
                )?])
            }
            Self::BuildingSelectionMarker {
                label,
                building_id,
                anchor,
            } => Ok(vec![building_selection_marker_object(
                label.as_ref(),
                building_kind(building_id),
                anchor.grid_position(),
            )?]),
            Self::ConstructionSiteSelectionMarker {
                label,
                building_id,
                anchor,
            } => Ok(vec![construction_site_selection_marker_object(
                label.as_ref(),
                ConstructionTarget(building_kind(building_id)),
                anchor.grid_position(),
            )?]),
            Self::CatalogBuildingRoster {
                first_row_origin,
                second_row_origin,
                first_row_len,
                column_spacing,
            } => {
                let construction_catalog = load_gameplay_catalogs_from_assets()
                    .map_err(|error| {
                        format!(
                            "failed to load gameplay catalogs for harness building roster scene: {error}"
                        )
                    })?
                    .construction_catalog;
                construction_catalog
                    .entries()
                    .enumerate()
                    .map(|(index, entry)| {
                        building_object(
                            entry.definition().label.to_string(),
                            entry.id().clone(),
                            catalog_building_roster_position(
                                index,
                                *first_row_len,
                                *column_spacing,
                                *first_row_origin,
                                *second_row_origin,
                            ),
                        )
                    })
                    .collect()
            }
        }
    }
}

fn catalog_building_roster_position(
    index: usize,
    first_row_len: usize,
    column_spacing: i32,
    first_row_origin: GridPositionManifest,
    second_row_origin: GridPositionManifest,
) -> GridPosition {
    if index < first_row_len {
        GridPosition::new(
            first_row_origin.x + (index as i32 * column_spacing),
            first_row_origin.y,
        )
    } else {
        GridPosition::new(
            second_row_origin.x + ((index - first_row_len) as i32 * column_spacing),
            second_row_origin.y,
        )
    }
}

fn load_fixed_scene_definitions() -> Result<Box<[FixedSceneDefinition]>, String> {
    serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/assets/data/presentation/fixed_harness_scenes.json"
    )))
    .map_err(|error| {
        format!("failed to deserialize fixed harness scenes from authored data: {error}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn building_roster_comparison_scene_covers_the_full_active_building_library() {
        let spec = fixed_scene_spec(HarnessScene::building_roster_comparison())
            .unwrap()
            .expect("test harness should resolve fixed building roster scene");
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let object_kinds = spec
            .objects
            .iter()
            .map(|object| object.kind.clone())
            .collect::<Vec<_>>();

        assert_eq!(
            object_kinds,
            construction_catalog
                .entries()
                .map(|entry| format!("building:{}", entry.definition().label))
                .chain(std::iter::once("citizen".to_string()))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn wildlife_locomotion_lineup_scene_covers_active_species_and_juveniles() {
        let spec = fixed_scene_spec(HarnessScene::wildlife_locomotion_lineup())
            .unwrap()
            .expect("test harness should resolve wildlife locomotion lineup scene");
        let object_pairs = spec
            .objects
            .iter()
            .map(|object| (object.label.clone(), object.kind.clone()))
            .collect::<Vec<_>>();

        assert_eq!(
            object_pairs,
            vec![
                ("Deer Adult Idle".to_string(), "wildlife:deer".to_string()),
                (
                    "Deer Juvenile Idle".to_string(),
                    "wildlife:deer".to_string(),
                ),
                ("Deer Adult Roam".to_string(), "wildlife:deer".to_string()),
                (
                    "Wild Pig Adult Idle".to_string(),
                    "wildlife:wild_pig".to_string(),
                ),
                (
                    "Wild Pig Juvenile Idle".to_string(),
                    "wildlife:wild_pig".to_string(),
                ),
                (
                    "Wild Pig Adult Roam".to_string(),
                    "wildlife:wild_pig".to_string(),
                ),
            ]
        );
    }

    #[test]
    fn cultivated_field_placeholder_scene_includes_mixed_progress_review_target() {
        let spec = fixed_scene_spec(HarnessScene::cultivated_field_placeholders())
            .unwrap()
            .expect("test harness should resolve cultivated field placeholder scene");

        assert!(
            spec.objects
                .iter()
                .any(|object| object.label == "Mixed Progress Field"),
            "expected cultivated field placeholder scene to include a mixed-state review target"
        );
    }

    #[test]
    fn exploration_fog_scenes_keep_ground_state_and_hidden_vs_ghosted_sources_explicit() {
        let normal = fixed_scene_spec(HarnessScene::exploration_fog_normal())
            .unwrap()
            .expect("test harness should resolve normal exploration fog scene");
        let debug = fixed_scene_spec(HarnessScene::exploration_fog_debug())
            .unwrap()
            .expect("test harness should resolve debug exploration fog scene");

        let normal_ground = normal
            .ground_visual
            .as_ref()
            .expect("normal exploration fog scene should author a ground visual");
        let debug_ground = debug
            .ground_visual
            .as_ref()
            .expect("debug exploration fog scene should author a ground visual");

        assert_eq!(normal_ground.surface, debug_ground.surface);
        assert_eq!(normal_ground.exploration, debug_ground.exploration);
        assert_eq!(normal_ground.mode, ExplorationPresentationMode::Normal);
        assert_eq!(
            debug_ground.mode,
            ExplorationPresentationMode::DebugFullVision
        );

        let normal_pairs = normal
            .objects
            .iter()
            .map(|object| (object.label.clone(), object.kind.clone()))
            .collect::<Vec<_>>();
        let debug_pairs = debug
            .objects
            .iter()
            .map(|object| (object.label.clone(), object.kind.clone()))
            .collect::<Vec<_>>();

        assert!(normal_pairs.iter().any(|(label, kind)| {
            label == "Hidden Timber Node" && kind == "resource_node:wood_logs:hidden"
        }));
        assert!(normal_pairs.iter().any(|(label, kind)| {
            label == "Hidden Wild Pig" && kind == "wildlife:wild_pig:hidden"
        }));
        assert!(debug_pairs.iter().any(|(label, kind)| {
            label == "Hidden Timber Node" && kind == "resource_node:wood_logs:ghosted"
        }));
        assert!(debug_pairs.iter().any(|(label, kind)| {
            label == "Hidden Wild Pig" && kind == "wildlife:wild_pig:ghosted"
        }));
    }
}
