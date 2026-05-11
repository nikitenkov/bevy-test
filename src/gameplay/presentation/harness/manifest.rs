use std::fs;

use super::scenes::HarnessSceneSpec;
use super::{
    HarnessManifest, HarnessManifestObject, HarnessManifestUiContract, VisualHarnessConfig,
};
use crate::prelude::*;

pub fn write_harness_manifest(
    config: &VisualHarnessConfig,
    scene: &HarnessSceneSpec,
) -> std::io::Result<()> {
    if let Some(parent) = config.manifest_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }

    let manifest = build_harness_manifest(config, scene);
    let manifest_json = serde_json::to_string_pretty(&manifest).map_err(std::io::Error::other)?;
    fs::write(&config.manifest_path, manifest_json)
}

pub fn build_harness_manifest(
    config: &VisualHarnessConfig,
    scene: &HarnessSceneSpec,
) -> HarnessManifest {
    HarnessManifest {
        scene_id: scene.scene.id().to_string(),
        scene_label: scene.label.to_string(),
        scene_description: scene.description.to_string(),
        object_count: scene.objects.len(),
        camera_preset: config.camera.id().to_string(),
        focus: [scene.focus.x, scene.focus.y],
        scene_extent: scene.extent,
        stage_size: scene.stage_size,
        capture_delay_frames: config.capture_delay_frames,
        output_path: config.output_path.clone(),
        objects: scene
            .objects
            .iter()
            .map(|object| HarnessManifestObject {
                label: object.label.to_string(),
                kind: object.kind.clone(),
            })
            .collect(),
        ui_contract_count: scene.ui_contracts.len(),
        ui_contracts: scene
            .ui_contracts
            .iter()
            .map(|contract| HarnessManifestUiContract {
                label: contract.label.to_string(),
                kind: contract.kind.to_string(),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;
    use crate::gameplay::presentation::harness::scenes::harness_scene_spec;
    use crate::gameplay::presentation::harness::{
        HarnessCameraPreset, HarnessManifestObject, HarnessScene, VisualHarnessConfig,
    };

    #[test]
    fn write_harness_manifest_records_scene_and_object_order_for_review_scripts() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let output_path = std::env::temp_dir().join(format!("gatherers-harness-{unique}.png"));
        let manifest_path = std::env::temp_dir().join(format!("gatherers-harness-{unique}.json"));
        let config = VisualHarnessConfig {
            scene: HarnessScene::resource_node_roster(),
            camera: HarnessCameraPreset::Comparison,
            output_path: output_path.clone(),
            manifest_path: manifest_path.clone(),
            capture_delay_frames: 12,
        };
        let scene = harness_scene_spec(HarnessScene::resource_node_roster())
            .expect("test harness should resolve the resource node roster scene");
        let expected_manifest = build_harness_manifest(&config, &scene);

        write_harness_manifest(&config, &scene).unwrap();

        let manifest = fs::read_to_string(&manifest_path).unwrap();
        let parsed: HarnessManifest = serde_json::from_str(&manifest).unwrap();
        let lines = manifest.lines().collect::<Vec<_>>();

        assert_eq!(parsed, expected_manifest);
        assert_eq!(
            &lines[..11],
            &[
                "{",
                "  \"scene_id\": \"resource_node_roster\",",
                "  \"scene_label\": \"Resource node roster\",",
                "  \"scene_description\": \"Starter sticks, fallen logs, stump, sapling, live timber, berry bush, wild barley patch, grain, porridge, stone, and primitive cultivation tool placeholders together to compare family separation across the active gathering roster.\",",
                "  \"object_count\": 11,",
                "  \"camera_preset\": \"comparison\",",
                "  \"focus\": [",
                "    4.1,",
                "    0.5",
                "  ],",
                "  \"scene_extent\": 11.2,"
            ]
        );
        assert!(lines[11].starts_with("  \"stage_size\": 20.0"));
        assert_eq!(parsed.capture_delay_frames, 12);
        assert_eq!(
            parsed.objects,
            vec![
                HarnessManifestObject {
                    label: "Sticks Node".to_string(),
                    kind: "resource_node:sticks".to_string(),
                },
                HarnessManifestObject {
                    label: "Wood Logs Node".to_string(),
                    kind: "resource_node:wood_logs".to_string(),
                },
                HarnessManifestObject {
                    label: "Forest Stump".to_string(),
                    kind: "resource_node:wood_logs@stump".to_string(),
                },
                HarnessManifestObject {
                    label: "Forest Sapling".to_string(),
                    kind: "resource_node:wood_logs@sapling".to_string(),
                },
                HarnessManifestObject {
                    label: "Live Timber Tree".to_string(),
                    kind: "resource_node:wood_logs".to_string(),
                },
                HarnessManifestObject {
                    label: "Berry Bush".to_string(),
                    kind: "resource_node:berries".to_string(),
                },
                HarnessManifestObject {
                    label: "Wild Barley Patch".to_string(),
                    kind: "resource_node:barley_sheaf".to_string(),
                },
                HarnessManifestObject {
                    label: "Barley Grain Node".to_string(),
                    kind: "resource_node:barley_grain".to_string(),
                },
                HarnessManifestObject {
                    label: "Barley Porridge Node".to_string(),
                    kind: "resource_node:barley_porridge".to_string(),
                },
                HarnessManifestObject {
                    label: "Stone Node".to_string(),
                    kind: "resource_node:stone".to_string(),
                },
                HarnessManifestObject {
                    label: "Primitive Spud Node".to_string(),
                    kind: "resource_node:primitive_spud".to_string(),
                },
            ]
        );
        assert_eq!(parsed.ui_contract_count, 0);
        assert!(parsed.ui_contracts.is_empty());

        let _ = fs::remove_file(output_path);
        let _ = fs::remove_file(manifest_path);
    }
}
