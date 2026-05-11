use serde::{Deserialize, Serialize};
use strum::{EnumIter, EnumMessage, EnumString, IntoStaticStr};

use crate::app::DEFAULT_SCREENSHOT_DELAY_FRAMES;
use crate::prelude::*;

mod cli;
mod manifest;
mod runtime;
mod scenes;

pub use self::cli::{
    list_harness_scenes, parse_visual_harness_args, resolve_visual_harness_artifacts,
};
pub use self::runtime::{build_headless_visual_harness_app, build_visual_harness_app};
#[cfg(test)]
pub use self::scenes::harness_scene_object_kinds;
#[allow(unused_imports)]
pub use self::scenes::{
    HarnessGoldenArtifactExpectation, HarnessSceneManifestExpectation,
    harness_scene_manifest_expectation, visual_harness_golden_expectations,
    visual_harness_semantic_review_scenes,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarnessScene(HarnessSceneKind);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HarnessSceneKind {
    Fixed(&'static str),
    Routine(&'static self::scenes::RoutineSceneDefinition),
}

impl std::str::FromStr for HarnessScene {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl HarnessScene {
    fn fixed(scene_id: &'static str) -> Self {
        Self(HarnessSceneKind::Fixed(scene_id))
    }

    pub fn citizen(life_state: crate::gameplay::ai::LifeState) -> Self {
        Self(HarnessSceneKind::Routine(scenes::citizen_scene_definition(
            life_state,
        )))
    }

    pub fn starter_stash() -> Self {
        Self(HarnessSceneKind::Routine(
            scenes::starter_stash_scene_definition(),
        ))
    }

    pub fn building(kind: crate::gameplay::construction::prelude::BuildingContentId) -> Self {
        Self(HarnessSceneKind::Routine(
            scenes::building_scene_definition(kind),
        ))
    }

    pub fn construction_site(
        kind: crate::gameplay::construction::prelude::BuildingContentId,
    ) -> Self {
        Self(HarnessSceneKind::Routine(
            scenes::construction_site_scene_definition(kind),
        ))
    }

    pub fn resource_node(kind: crate::gameplay::settlement::ResourceId) -> Self {
        Self(HarnessSceneKind::Routine(
            scenes::resource_node_scene_definition(kind),
        ))
    }

    pub fn citizen_hut_scale() -> Self {
        Self::fixed("citizen_hut_scale")
    }

    pub fn citizen_group_lineup() -> Self {
        Self::fixed("citizen_group_lineup")
    }

    pub fn citizen_locomotion_lineup() -> Self {
        Self::fixed("citizen_locomotion_lineup")
    }

    pub fn wildlife_locomotion_lineup() -> Self {
        Self::fixed("wildlife_locomotion_lineup")
    }

    pub fn building_roster_comparison() -> Self {
        Self::fixed("building_roster_comparison")
    }

    pub fn resource_node_comparison() -> Self {
        Self::fixed("resource_node_comparison")
    }

    pub fn resource_node_roster() -> Self {
        Self::fixed("resource_node_roster")
    }

    pub fn cultivated_field_placeholders() -> Self {
        Self::fixed("cultivated_field_placeholders")
    }

    pub fn starter_camp_composition() -> Self {
        Self::fixed("starter_camp_composition")
    }

    pub fn human_camp_readability() -> Self {
        Self::fixed("human_camp_readability")
    }

    pub fn human_activity_crowd() -> Self {
        Self::fixed("human_activity_crowd")
    }

    pub fn human_crowd_overlap() -> Self {
        Self::fixed("human_crowd_overlap")
    }

    pub fn active_build_preview() -> Self {
        Self::fixed("active_build_preview")
    }

    pub fn invalid_build_preview() -> Self {
        Self::fixed("invalid_build_preview")
    }

    pub fn selected_storage_hut() -> Self {
        Self::fixed("selected_storage_hut")
    }

    pub fn selected_crafters_hut() -> Self {
        Self::fixed("selected_crafters_hut")
    }

    pub fn selected_campfire_site() -> Self {
        Self::fixed("selected_campfire_site")
    }

    pub fn storage_pressure_camp() -> Self {
        Self::fixed("storage_pressure_camp")
    }

    pub fn winter_pressure_camp() -> Self {
        Self::fixed("winter_pressure_camp")
    }

    pub fn exploration_fog_normal() -> Self {
        Self::fixed("exploration_fog_normal")
    }

    pub fn exploration_fog_debug() -> Self {
        Self::fixed("exploration_fog_debug")
    }

    const fn routine_definition(self) -> Option<&'static self::scenes::RoutineSceneDefinition> {
        match self.0 {
            HarnessSceneKind::Routine(scene) => Some(scene),
            HarnessSceneKind::Fixed(_) => None,
        }
    }

    /// Parse a visual harness scene from its stable id.
    pub fn parse(value: &str) -> Result<Self, String> {
        if let Some(scene) = scenes::fixed_scene_definition(value)? {
            return Ok(Self(HarnessSceneKind::Fixed(scene.id.as_ref())));
        }
        if let Some(scene) = scenes::parse_routine_scene(value)? {
            return Ok(Self(HarnessSceneKind::Routine(scene)));
        }
        Err(format!("unknown harness scene `{value}`"))
    }

    pub fn id(self) -> String {
        match self.0 {
            HarnessSceneKind::Fixed(scene_id) => scene_id.to_string(),
            HarnessSceneKind::Routine(scene) => scene.id.to_string(),
        }
    }

    pub fn try_label(self) -> Result<String, String> {
        match self.0 {
            HarnessSceneKind::Fixed(scene_id) => scenes::fixed_scene_definition(scene_id)?
                .map(|scene| scene.label.to_string())
                .ok_or_else(|| format!("missing fixed harness scene `{scene_id}`")),
            HarnessSceneKind::Routine(scene) => Ok(scene.label.to_string()),
        }
    }

    pub fn label(self) -> String {
        self.try_label()
            .expect("test harness scenes should resolve labels")
    }

    pub fn try_description(self) -> Result<String, String> {
        match self.0 {
            HarnessSceneKind::Fixed(scene_id) => scenes::fixed_scene_definition(scene_id)?
                .map(|scene| scene.description.to_string())
                .ok_or_else(|| format!("missing fixed harness scene `{scene_id}`")),
            HarnessSceneKind::Routine(scene) => Ok(scene.description.to_string()),
        }
    }

    pub fn description(self) -> String {
        self.try_description()
            .expect("test harness scenes should resolve descriptions")
    }

    pub fn try_iter() -> Result<Vec<Self>, String> {
        let mut scenes = scenes::routine_scene_definitions()?
            .map(|scene| Self(HarnessSceneKind::Routine(scene)))
            .collect::<Vec<_>>();
        scenes.extend(
            scenes::fixed_scene_definitions()?
                .map(|scene| Self(HarnessSceneKind::Fixed(scene.id.as_ref()))),
        );
        Ok(scenes)
    }

    pub fn iter() -> impl Iterator<Item = Self> {
        Self::try_iter()
            .expect("test harness scenes should enumerate authored scenes")
            .into_iter()
    }

    fn fixed_iter() -> impl Iterator<Item = Self> {
        scenes::fixed_scene_definitions()
            .expect("test harness should enumerate fixed scenes")
            .map(|scene| Self(HarnessSceneKind::Fixed(scene.id.as_ref())))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, EnumMessage, EnumString, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum HarnessCameraPreset {
    #[strum(message = "Gameplay", detailed_message = "RTS-style gameplay angle.")]
    Gameplay,
    #[strum(message = "Product", detailed_message = "Closer product-review angle.")]
    Product,
    #[strum(
        message = "Comparison",
        detailed_message = "Wider framing for multi-object proportion checks."
    )]
    Comparison,
    #[strum(
        message = "Turntable",
        detailed_message = "Product angle with deterministic per-frame orbit before capture."
    )]
    Turntable,
}

impl HarnessCameraPreset {
    /// Parse a camera preset from its stable id.
    pub fn parse(value: &str) -> Result<Self, strum::ParseError> {
        value.parse::<Self>()
    }

    pub fn id(self) -> &'static str {
        self.into()
    }

    pub fn label(self) -> &'static str {
        self.get_message()
            .expect("camera presets should declare labels")
    }

    pub fn description(self) -> &'static str {
        self.get_detailed_message()
            .expect("camera presets should declare descriptions")
    }

    pub const fn pitch_radians(self) -> f32 {
        match self {
            Self::Gameplay => 55.0_f32.to_radians(),
            Self::Product | Self::Turntable => 34.0_f32.to_radians(),
            Self::Comparison => 46.0_f32.to_radians(),
        }
    }

    pub const fn yaw_radians(self) -> f32 {
        match self {
            Self::Gameplay => 0.34,
            Self::Product | Self::Turntable => 0.92,
            Self::Comparison => 0.62,
        }
    }

    pub const fn distance_multiplier(self) -> f32 {
        match self {
            Self::Gameplay => 4.2,
            Self::Product | Self::Turntable => 3.8,
            Self::Comparison => 4.6,
        }
    }

    pub const fn orbit_radians_per_frame(self) -> f32 {
        match self {
            Self::Turntable => 0.045,
            Self::Gameplay | Self::Product | Self::Comparison => 0.0,
        }
    }

    pub const fn default_capture_delay_frames(self) -> u16 {
        match self {
            Self::Turntable => 24,
            Self::Gameplay | Self::Product | Self::Comparison => DEFAULT_SCREENSHOT_DELAY_FRAMES,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisualHarnessCli {
    pub scene: Option<HarnessScene>,
    pub camera: Option<HarnessCameraPreset>,
    pub output_path: Option<PathBuf>,
    pub manifest_path: Option<PathBuf>,
    pub capture_delay_frames: Option<u16>,
    pub list_scenes: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessSceneListing {
    pub scene: HarnessScene,
    pub description: String,
}

/// Build the manifest a visual harness run would emit for the provided CLI configuration without
/// booting the renderer.
pub fn preview_harness_manifest(cli: VisualHarnessCli) -> Result<HarnessManifest, String> {
    let config = cli::resolve_visual_harness_config(cli)?;
    let scene = scenes::harness_scene_spec(config.scene)?;
    Ok(manifest::build_harness_manifest(&config, &scene))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HarnessManifest {
    pub scene_id: String,
    pub scene_label: String,
    pub scene_description: String,
    pub object_count: usize,
    pub camera_preset: String,
    pub focus: [f32; 2],
    pub scene_extent: f32,
    pub stage_size: f32,
    pub capture_delay_frames: u16,
    pub output_path: PathBuf,
    pub objects: Vec<HarnessManifestObject>,
    pub ui_contract_count: usize,
    pub ui_contracts: Vec<HarnessManifestUiContract>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarnessManifestObject {
    pub label: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarnessManifestUiContract {
    pub label: String,
    pub kind: String,
}

#[derive(Resource, Debug, Clone)]
pub struct VisualHarnessConfig {
    pub scene: HarnessScene,
    pub camera: HarnessCameraPreset,
    pub output_path: PathBuf,
    pub manifest_path: PathBuf,
    pub capture_delay_frames: u16,
}

#[cfg(test)]
mod tests {
    use strum::IntoEnumIterator;

    use super::*;

    #[test]
    fn harness_scene_ids_labels_and_descriptions_stay_in_declared_order() {
        let scenes: Vec<_> = HarnessScene::iter().collect();

        assert_eq!(
            scenes
                .iter()
                .copied()
                .map(HarnessScene::id)
                .collect::<Vec<_>>(),
            vec![
                "citizen_alive",
                "citizen_dead",
                "starter_stash",
                "tent",
                "hut",
                "storage_hut",
                "campfire",
                "drying_rack",
                "crafters_hut",
                "tent_site",
                "hut_site",
                "storage_hut_site",
                "campfire_site",
                "drying_rack_site",
                "crafters_hut_site",
                "raw_food_node",
                "apples_node",
                "raw_fish_node",
                "raw_meat_node",
                "cooked_fish_node",
                "cooked_meat_node",
                "barley_grain_node",
                "barley_porridge_node",
                "dried_fish_node",
                "dried_meat_node",
                "sticks_node",
                "wood_logs_node",
                "barley_sheaf_node",
                "stone_node",
                "wooden_harpoon_node",
                "primitive_knife_node",
                "wooden_spear_node",
                "stone_axe_node",
                "primitive_spud_node",
                "citizen_hut_scale",
                "citizen_group_lineup",
                "citizen_locomotion_lineup",
                "wildlife_locomotion_lineup",
                "building_roster_comparison",
                "resource_node_comparison",
                "resource_node_roster",
                "cultivated_field_placeholders",
                "starter_camp_composition",
                "human_camp_readability",
                "human_activity_crowd",
                "human_crowd_overlap",
                "active_build_preview",
                "invalid_build_preview",
                "selected_storage_hut",
                "selected_crafters_hut",
                "selected_campfire_site",
                "storage_pressure_camp",
                "winter_pressure_camp",
                "exploration_fog_normal",
                "exploration_fog_debug",
            ]
        );
        assert_eq!(
            HarnessScene::citizen(crate::gameplay::ai::LifeState::Alive).label(),
            "Citizen marker"
        );
        assert!(
            HarnessScene::starter_camp_composition()
                .description()
                .contains("Small camp composition")
        );

        for scene in scenes {
            assert_eq!(HarnessScene::parse(&scene.id()).unwrap(), scene);
        }

        // Verify special case stable id
        assert_eq!(
            HarnessScene::parse("raw_food_node").unwrap(),
            HarnessScene::resource_node(test_id("berries"))
        );
        assert_eq!(
            HarnessScene::resource_node(test_id("berries")).id(),
            "raw_food_node"
        );
    }

    #[test]
    fn harness_camera_presets_expose_stable_ids_labels_and_descriptions() {
        let presets: Vec<_> = HarnessCameraPreset::iter().collect();

        assert_eq!(
            presets
                .iter()
                .copied()
                .map(HarnessCameraPreset::id)
                .collect::<Vec<_>>(),
            vec!["gameplay", "product", "comparison", "turntable"]
        );
        assert_eq!(
            presets
                .iter()
                .copied()
                .map(HarnessCameraPreset::label)
                .collect::<Vec<_>>(),
            vec!["Gameplay", "Product", "Comparison", "Turntable"]
        );
        assert_eq!(
            HarnessCameraPreset::Turntable.description(),
            "Product angle with deterministic per-frame orbit before capture."
        );

        for preset in presets {
            assert_eq!(HarnessCameraPreset::parse(preset.id()).unwrap(), preset);
        }
    }
}
