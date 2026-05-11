use super::super::HarnessScene;
use super::harness_scene_spec;

use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct HarnessSceneManifestExpectation {
    pub scene_id: String,
    pub scene_label: String,
    pub scene_description: String,
    pub camera_preset: String,
    pub capture_delay_frames: u16,
    pub object_count: usize,
    pub ui_contract_count: usize,
    pub focus: [f32; 2],
    pub scene_extent: f32,
    pub stage_size: f32,
    pub object_pairs: Vec<(String, String)>,
    pub ui_contract_pairs: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarnessGoldenArtifactExpectation {
    pub scene: HarnessScene,
    pub golden_hash: u64,
    pub golden_size: u64,
}

static VISUAL_HARNESS_GOLDEN_EXPECTATIONS: LazyLock<[HarnessGoldenArtifactExpectation; 2]> =
    LazyLock::new(|| {
        [
            HarnessGoldenArtifactExpectation {
                scene: HarnessScene::citizen(crate::gameplay::ai::LifeState::Alive),
                golden_hash: 11_737_186_735_576_366_231,
                golden_size: 375_631,
            },
            HarnessGoldenArtifactExpectation {
                scene: HarnessScene::parse("campfire_site").unwrap(),
                golden_hash: 15_848_389_938_374_288_164,
                golden_size: 333_333,
            },
        ]
    });

static VISUAL_HARNESS_SEMANTIC_REVIEW_SCENES: LazyLock<Box<[HarnessScene]>> = LazyLock::new(|| {
    HarnessScene::fixed_iter()
        .collect::<Vec<_>>()
        .into_boxed_slice()
});

pub fn harness_scene_manifest_expectation(scene: HarnessScene) -> HarnessSceneManifestExpectation {
    let spec = harness_scene_spec(scene)
        .expect("test harness scenes should resolve manifest expectations");

    HarnessSceneManifestExpectation {
        scene_id: spec.scene.id(),
        scene_label: spec.label.to_string(),
        scene_description: spec.description.to_string(),
        camera_preset: spec.default_camera.id().to_string(),
        capture_delay_frames: spec.default_camera.default_capture_delay_frames(),
        object_count: spec.objects.len(),
        ui_contract_count: spec.ui_contracts.len(),
        focus: [spec.focus.x, spec.focus.y],
        scene_extent: spec.extent,
        stage_size: spec.stage_size,
        object_pairs: spec
            .objects
            .iter()
            .map(|object| (object.label.to_string(), object.kind.clone()))
            .collect(),
        ui_contract_pairs: spec
            .ui_contracts
            .iter()
            .map(|contract| (contract.label.to_string(), contract.kind.to_string()))
            .collect(),
    }
}

pub fn visual_harness_semantic_review_scenes() -> &'static [HarnessScene] {
    &VISUAL_HARNESS_SEMANTIC_REVIEW_SCENES
}

pub fn visual_harness_golden_expectations() -> &'static [HarnessGoldenArtifactExpectation] {
    &*VISUAL_HARNESS_GOLDEN_EXPECTATIONS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::presentation::harness::HarnessScene;

    fn assert_f32_eq(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < f32::EPSILON);
    }

    fn assert_f32_array_eq(actual: [f32; 2], expected: [f32; 2]) {
        for (actual, expected) in actual.into_iter().zip(expected) {
            assert_f32_eq(actual, expected);
        }
    }

    fn assert_contains_pair(pairs: &[(String, String)], expected_label: &str, expected_kind: &str) {
        assert!(
            pairs
                .iter()
                .any(|(label, kind)| label == expected_label && kind == expected_kind),
            "expected pair ({expected_label}, {expected_kind}) in {pairs:?}"
        );
    }

    #[test]
    fn harness_scene_manifest_expectations_cover_every_declared_scene() {
        for scene in HarnessScene::iter() {
            let expectation = harness_scene_manifest_expectation(scene);

            assert_eq!(expectation.scene_id, scene.id());
            assert!(!expectation.scene_label.is_empty());
            assert!(!expectation.scene_description.is_empty());
            assert!(expectation.capture_delay_frames > 0);
            assert!(expectation.object_count > 0);
            assert_eq!(expectation.object_count, expectation.object_pairs.len());
            assert_eq!(
                expectation.ui_contract_count,
                expectation.ui_contract_pairs.len()
            );
        }
    }

    #[test]
    fn semantic_review_scenes_cover_every_fixed_scene_without_overlapping_goldens() {
        let semantic_scenes = visual_harness_semantic_review_scenes();
        let fixed_scenes = HarnessScene::fixed_iter().collect::<Vec<_>>();

        assert_eq!(semantic_scenes, fixed_scenes.as_slice());
        for golden in visual_harness_golden_expectations() {
            assert!(
                !semantic_scenes.contains(&golden.scene),
                "golden scene {} should not also live in the semantic pack",
                golden.scene.id()
            );
        }
    }

    #[test]
    fn starter_camp_manifest_expectation_tracks_scene_spec_metadata() {
        let expectation =
            harness_scene_manifest_expectation(HarnessScene::starter_camp_composition());

        assert_eq!(expectation.scene_id, "starter_camp_composition");
        assert_eq!(expectation.camera_preset, "gameplay");
        assert_eq!(expectation.object_count, 6);
        assert_eq!(expectation.ui_contract_count, 0);
        assert_f32_array_eq(expectation.focus, [0.6, 0.8]);
        assert_f32_eq(expectation.scene_extent, 7.0);
        assert_f32_eq(expectation.stage_size, 16.0);
        assert_contains_pair(&expectation.object_pairs, "Starter Stash", "starter_stash");
    }

    #[test]
    fn building_roster_manifest_expectation_tracks_catalog_order() {
        let expectation =
            harness_scene_manifest_expectation(HarnessScene::building_roster_comparison());
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();

        assert_eq!(expectation.scene_id, "building_roster_comparison");
        assert_eq!(expectation.camera_preset, "comparison");
        assert_eq!(
            expectation.object_count,
            construction_catalog.entries().count() + 1
        );
        assert_eq!(expectation.ui_contract_count, 0);
        assert_f32_array_eq(expectation.focus, [0.6, 0.7]);
        assert_f32_eq(expectation.scene_extent, 8.4);
        assert_f32_eq(expectation.stage_size, 20.0);
        assert_eq!(
            expectation.object_pairs,
            construction_catalog
                .entries()
                .map(|entry| {
                    (
                        entry.definition().label.to_string(),
                        format!("building:{}", entry.definition().label),
                    )
                })
                .chain(std::iter::once((
                    "Citizen".to_string(),
                    "citizen".to_string()
                )))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn resource_node_roster_manifest_expectation_tracks_live_timber_review_coverage() {
        let expectation = harness_scene_manifest_expectation(HarnessScene::resource_node_roster());

        assert_eq!(expectation.scene_id, "resource_node_roster");
        assert_eq!(expectation.camera_preset, "comparison");
        assert_eq!(expectation.object_count, 11);
        assert_eq!(expectation.ui_contract_count, 0);
        assert_contains_pair(
            &expectation.object_pairs,
            "Forest Stump",
            "resource_node:wood_logs@stump",
        );
        assert_contains_pair(
            &expectation.object_pairs,
            "Forest Sapling",
            "resource_node:wood_logs@sapling",
        );
        assert_contains_pair(
            &expectation.object_pairs,
            "Live Timber Tree",
            "resource_node:wood_logs",
        );
        assert_contains_pair(
            &expectation.object_pairs,
            "Berry Bush",
            "resource_node:berries",
        );
        assert_contains_pair(
            &expectation.object_pairs,
            "Wild Barley Patch",
            "resource_node:barley_sheaf",
        );
        assert_contains_pair(
            &expectation.object_pairs,
            "Barley Grain Node",
            "resource_node:barley_grain",
        );
        assert_contains_pair(
            &expectation.object_pairs,
            "Barley Porridge Node",
            "resource_node:barley_porridge",
        );
        assert_contains_pair(
            &expectation.object_pairs,
            "Primitive Spud Node",
            "resource_node:primitive_spud",
        );
        assert_f32_array_eq(expectation.focus, [4.1, 0.5]);
        assert_f32_eq(expectation.scene_extent, 11.2);
    }

    #[test]
    fn human_activity_crowd_manifest_expectation_tracks_motion_scene_metadata() {
        let expectation = harness_scene_manifest_expectation(HarnessScene::human_activity_crowd());

        assert_eq!(expectation.scene_id, "human_activity_crowd");
        assert_eq!(expectation.camera_preset, "gameplay");
        assert_eq!(expectation.object_count, 10);
        assert_eq!(expectation.ui_contract_count, 0);
        assert_f32_array_eq(expectation.focus, [1.2, 0.9]);
        assert_f32_eq(expectation.scene_extent, 8.8);
        assert_f32_eq(expectation.stage_size, 20.0);
        assert_contains_pair(&expectation.object_pairs, "Citizen Working", "citizen");
    }

    #[test]
    fn human_crowd_overlap_manifest_expectation_tracks_overlap_scene_metadata() {
        let expectation = harness_scene_manifest_expectation(HarnessScene::human_crowd_overlap());

        assert_eq!(expectation.scene_id, "human_crowd_overlap");
        assert_eq!(expectation.camera_preset, "gameplay");
        assert_eq!(expectation.object_count, 11);
        assert_eq!(expectation.ui_contract_count, 0);
        assert_f32_array_eq(expectation.focus, [1.0, 0.9]);
        assert_f32_eq(expectation.scene_extent, 8.4);
        assert_f32_eq(expectation.stage_size, 20.0);
        assert_contains_pair(
            &expectation.object_pairs,
            "Citizen Carry Occluded",
            "citizen",
        );
    }

    #[test]
    fn active_build_preview_manifest_expectation_tracks_preview_scene_metadata() {
        let expectation = harness_scene_manifest_expectation(HarnessScene::active_build_preview());

        assert_eq!(expectation.scene_id, "active_build_preview");
        assert_eq!(expectation.camera_preset, "gameplay");
        assert_eq!(expectation.object_count, 6);
        assert_eq!(expectation.ui_contract_count, 2);
        assert_f32_array_eq(expectation.focus, [1.8, 1.0]);
        assert_f32_eq(expectation.scene_extent, 8.8);
        assert_f32_eq(expectation.stage_size, 20.0);
        assert_contains_pair(
            &expectation.object_pairs,
            "Crafter's Hut Preview",
            "build_preview:Crafter's Hut:valid",
        );
        assert_contains_pair(
            &expectation.ui_contract_pairs,
            "Build Panel Open",
            "hud:management_panel:build",
        );
        assert_contains_pair(
            &expectation.ui_contract_pairs,
            "Placement Valid",
            "hud:build_status:valid_preview",
        );
    }

    #[test]
    fn invalid_build_preview_manifest_expectation_tracks_ui_state_metadata() {
        let expectation = harness_scene_manifest_expectation(HarnessScene::invalid_build_preview());

        assert_eq!(expectation.scene_id, "invalid_build_preview");
        assert_eq!(expectation.camera_preset, "gameplay");
        assert_eq!(expectation.object_count, 6);
        assert_eq!(expectation.ui_contract_count, 2);
        assert_f32_array_eq(expectation.focus, [0.8, 0.9]);
        assert_f32_eq(expectation.scene_extent, 8.6);
        assert_f32_eq(expectation.stage_size, 20.0);
        assert_contains_pair(
            &expectation.object_pairs,
            "Crafter's Hut Preview",
            "build_preview:Crafter's Hut:invalid",
        );
        assert_contains_pair(
            &expectation.ui_contract_pairs,
            "Placement Invalid",
            "hud:build_status:invalid_preview",
        );
    }

    #[test]
    fn selected_storage_hut_manifest_expectation_tracks_selection_scene_metadata() {
        let expectation = harness_scene_manifest_expectation(HarnessScene::selected_storage_hut());

        assert_eq!(expectation.scene_id, "selected_storage_hut");
        assert_eq!(expectation.camera_preset, "gameplay");
        assert_eq!(expectation.object_count, 7);
        assert_eq!(expectation.ui_contract_count, 1);
        assert_f32_array_eq(expectation.focus, [1.5, 1.0]);
        assert_f32_eq(expectation.scene_extent, 8.8);
        assert_f32_eq(expectation.stage_size, 20.0);
        assert_contains_pair(
            &expectation.object_pairs,
            "Storage Hut Selected",
            "selection_marker",
        );
        assert_contains_pair(
            &expectation.ui_contract_pairs,
            "Inspection: Storage Hut",
            "hud:inspection:building_storage_hut",
        );
    }

    #[test]
    fn selected_crafters_hut_manifest_expectation_tracks_workstation_selection_metadata() {
        let expectation = harness_scene_manifest_expectation(HarnessScene::selected_crafters_hut());

        assert_eq!(expectation.scene_id, "selected_crafters_hut");
        assert_eq!(expectation.camera_preset, "gameplay");
        assert_eq!(expectation.object_count, 7);
        assert_eq!(expectation.ui_contract_count, 1);
        assert_f32_array_eq(expectation.focus, [2.6, 1.0]);
        assert_f32_eq(expectation.scene_extent, 8.6);
        assert_f32_eq(expectation.stage_size, 20.0);
        assert_contains_pair(
            &expectation.object_pairs,
            "Crafter's Hut Selected",
            "selection_marker",
        );
        assert_contains_pair(
            &expectation.ui_contract_pairs,
            "Inspection: Crafter's Hut Workbench",
            "hud:inspection:building_crafters_hut_workbench",
        );
    }

    #[test]
    fn selected_campfire_site_manifest_expectation_tracks_construction_selection_metadata() {
        let expectation =
            harness_scene_manifest_expectation(HarnessScene::selected_campfire_site());

        assert_eq!(expectation.scene_id, "selected_campfire_site");
        assert_eq!(expectation.camera_preset, "gameplay");
        assert_eq!(expectation.object_count, 7);
        assert_eq!(expectation.ui_contract_count, 1);
        assert_f32_array_eq(expectation.focus, [1.3, 0.9]);
        assert_f32_eq(expectation.scene_extent, 8.4);
        assert_f32_eq(expectation.stage_size, 19.0);
        assert_contains_pair(
            &expectation.object_pairs,
            "Campfire Site",
            "construction_site:Campfire",
        );
        assert_contains_pair(
            &expectation.object_pairs,
            "Campfire Site Selected",
            "selection_marker",
        );
        assert_contains_pair(
            &expectation.ui_contract_pairs,
            "Inspection: Campfire Site",
            "hud:inspection:construction_site_campfire",
        );
    }

    #[test]
    fn storage_pressure_manifest_expectation_tracks_gameplay_state_metadata() {
        let expectation = harness_scene_manifest_expectation(HarnessScene::storage_pressure_camp());

        assert_eq!(expectation.scene_id, "storage_pressure_camp");
        assert_eq!(expectation.camera_preset, "gameplay");
        assert_eq!(expectation.object_count, 10);
        assert_eq!(expectation.ui_contract_count, 1);
        assert_f32_array_eq(expectation.focus, [2.2, 1.1]);
        assert_f32_eq(expectation.scene_extent, 9.4);
        assert_f32_eq(expectation.stage_size, 22.0);
        assert_contains_pair(
            &expectation.object_pairs,
            "Storage Hut",
            "building:Storage Hut",
        );
        assert_contains_pair(
            &expectation.ui_contract_pairs,
            "Warning Banner: Storage Pressure",
            "hud:warning_banner:storage_pressure",
        );
    }

    #[test]
    fn winter_pressure_manifest_expectation_tracks_alert_heavy_scene_metadata() {
        let expectation = harness_scene_manifest_expectation(HarnessScene::winter_pressure_camp());

        assert_eq!(expectation.scene_id, "winter_pressure_camp");
        assert_eq!(expectation.camera_preset, "gameplay");
        assert_eq!(expectation.object_count, 10);
        assert_eq!(expectation.ui_contract_count, 2);
        assert_f32_array_eq(expectation.focus, [2.0, 1.0]);
        assert_f32_eq(expectation.scene_extent, 9.6);
        assert_f32_eq(expectation.stage_size, 22.0);
        assert_contains_pair(
            &expectation.object_pairs,
            "Dried Fish Reserve",
            "resource_node:dried_fish",
        );
        assert_contains_pair(
            &expectation.ui_contract_pairs,
            "Warning Banner: Winter Pressure",
            "hud:warning_banner:winter_pressure",
        );
        assert_contains_pair(
            &expectation.ui_contract_pairs,
            "Target Summary: Winter Food Reserve",
            "hud:target_summary:winter_food_reserve",
        );
    }

    #[test]
    fn exploration_fog_normal_manifest_expectation_tracks_hidden_source_review_contracts() {
        let expectation =
            harness_scene_manifest_expectation(HarnessScene::exploration_fog_normal());

        assert_eq!(expectation.scene_id, "exploration_fog_normal");
        assert_eq!(expectation.camera_preset, "gameplay");
        assert_eq!(expectation.object_count, 4);
        assert_eq!(expectation.ui_contract_count, 0);
        assert_f32_array_eq(expectation.focus, [3.5, 2.2]);
        assert_f32_eq(expectation.scene_extent, 7.8);
        assert_f32_eq(expectation.stage_size, 12.0);
        assert_contains_pair(
            &expectation.object_pairs,
            "Discovered Timber Node",
            "resource_node:wood_logs",
        );
        assert_contains_pair(
            &expectation.object_pairs,
            "Hidden Timber Node",
            "resource_node:wood_logs:hidden",
        );
        assert_contains_pair(
            &expectation.object_pairs,
            "Hidden Wild Pig",
            "wildlife:wild_pig:hidden",
        );
    }

    #[test]
    fn exploration_fog_debug_manifest_expectation_tracks_ghosted_source_review_contracts() {
        let expectation = harness_scene_manifest_expectation(HarnessScene::exploration_fog_debug());

        assert_eq!(expectation.scene_id, "exploration_fog_debug");
        assert_eq!(expectation.camera_preset, "gameplay");
        assert_eq!(expectation.object_count, 4);
        assert_eq!(expectation.ui_contract_count, 0);
        assert_f32_array_eq(expectation.focus, [3.5, 2.2]);
        assert_f32_eq(expectation.scene_extent, 7.8);
        assert_f32_eq(expectation.stage_size, 12.0);
        assert_contains_pair(
            &expectation.object_pairs,
            "Hidden Timber Node",
            "resource_node:wood_logs:ghosted",
        );
        assert_contains_pair(
            &expectation.object_pairs,
            "Hidden Wild Pig",
            "wildlife:wild_pig:ghosted",
        );
    }

    #[test]
    fn golden_expectations_reference_declared_scenes() {
        for expectation in visual_harness_golden_expectations() {
            assert_eq!(
                harness_scene_manifest_expectation(expectation.scene).scene_id,
                expectation.scene.id()
            );
            assert!(expectation.golden_size > 0);
        }
    }
}
